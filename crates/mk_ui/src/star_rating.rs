//! `StarRating`: the web `components/star-rating/` — stars outlined in the surface tone, filled
//! with the star colour, with a caption beside them.
//!
//! Pointing previews the stars in a 20 ms cascade; choosing one springs the chosen star from
//! `1.45` / `-12°` to `1` / `0` in `0.8 s` on GSAP `elastic.out(1, .45)` (`star-rating/engine.ts:166`,
//! `ELASTIC` in `core/gsap.ts:9`), throws a 6-particle burst (`engine.ts:168`) and lifts the stars
//! before it `0.8 -> 1` in `0.4 s` `back.out(3)` every 30 ms (`engine.ts:167`). The caption
//! ("Excelente") swaps with a short fade/rise (`engine.ts:141-150`). `allow_clear` lets a click on
//! the chosen star clear it (`engine.ts:193-205`). `readonly` draws a fixed value, fractions
//! included, with its number as the caption (`engine.ts:78-86`, `:128-134`).
//!
//! Dimensions and colours are the web's (`star-rating.css:5-73`): `--mk-star-size` `2rem` (32 px),
//! a `0.15rem` (2.4 px) gap between stars, each star a `star_size + 0.5rem` (40 px) round hit box,
//! `fill: var(--mk-surface-4)` when empty and `#f5b301` when full, the preview one step lighter
//! (`color-mix(star 75%, white)`), the caption at least `5.5rem` (88 px) wide in `0.9375rem`
//! (15 px) medium muted, and the group `0.75rem` (12 px) apart from the caption.
//!
//! # GPUI notes
//!
//! The star is the exact SVG path of the web (`engine.ts:36`, a 10-vertex polygon on `0 0 24 24`),
//! painted with `PathBuilder` and scaled/rotated around the SVG box centre like the transform does.
//! Fractions clip the filled path to the left `fill` of the box (the web `clip-path: inset(0
//! calc(100% - fill) 0 0)`). GPUI cannot blur, so the caption's `blur(4px)` is approximated with
//! opacity + a 3 px rise. The star rotation is real (the polygon is rotated) rather than an
//! approximation.
//!
//! Keyboard: the group is one Tab stop (the chosen star, or the first); `←` / `↑` / `→` / `↓`
//! move the selection with wrapping, `Home` / `End` jump to the extremes, like native radios plus
//! the extremes the desktop asks for. Reduced motion snaps everything; nothing asks for frames at
//! rest.
//!
//! ```ignore
//! StarRating::new("session", &theme, self.score as f32)
//!     .allow_clear(true)
//!     .on_change(move |value, _, cx| {
//!         entity.update(cx, |this, cx| {
//!             this.score = value.round() as u8;
//!             cx.notify();
//!         });
//!     })
//! ```

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, ClickEvent, ElementId, FontWeight, IntoElement, KeyDownEvent, Pixels, Point,
    RenderOnce, Rgba, SharedString, Window, canvas, div, point, prelude::*, px,
};
use mk_theme::{Theme, rgb};

use crate::focus;
use crate::layout_probe::{BoxKind, mark};
use crate::motion::{self, Burst, ELASTIC_WEB, ElasticOut, NumberFormat, back_out, now};

/// Default star size (`star-rating.css:5` `--mk-star-size: 2rem`).
pub const STAR_SIZE: f32 = 32.0;
/// Extra hit area around a star (`star-rating.css:24` `calc(var(--mk-star-size) + .5rem)`).
pub const STAR_HIT_PADDING: f32 = 8.0;
/// Gap between stars (`star-rating.css:17` `gap: .15rem`).
pub const STAR_GAP: f32 = 2.4;
/// Gap between the stars and the caption (`star-rating.css:9` `gap: .75rem`).
pub const CAPTION_GAP: f32 = 12.0;
/// Minimum caption width (`star-rating.css:68` `min-width: 5.5rem`).
pub const CAPTION_MIN_WIDTH: f32 = 88.0;
/// Caption font size (`star-rating.css:70` `font-size: .9375rem`).
pub const CAPTION_FONT_SIZE: f32 = 15.0;
/// The web star colour (`star-rating.css:6` `--mk-star-color: #f5b301`).
pub const STAR_COLOR: Rgba = Rgba {
    r: 245.0 / 255.0,
    g: 179.0 / 255.0,
    b: 1.0 / 255.0,
    a: 1.0,
};
/// How much of the star colour the preview keeps (`star-rating.css:53-55` `color-mix(... 75%, white)`).
pub const PREVIEW_MIX: f32 = 0.75;
/// Chosen star start scale (`engine.ts:166` `scale: 1.45`).
pub const CHOOSE_SCALE: f32 = 1.45;
/// Chosen star start rotation in degrees (`engine.ts:166` `rotation: -12`).
pub const CHOOSE_ROTATION: f32 = -12.0;
/// Chosen star spring duration (`engine.ts:166` `.8` s).
pub const CHOOSE_DURATION: Duration = Duration::from_millis(800);
/// Stars before the chosen one start from this scale (`engine.ts:167` `scale: .8`).
pub const PREVIOUS_SCALE: f32 = 0.8;
/// Stars before the chosen one settle in (`engine.ts:167` `.4` s `back.out(3)`).
pub const PREVIOUS_DURATION: Duration = Duration::from_millis(400);
/// Stagger between the leading stars (`engine.ts:167` `stagger: .03`).
pub const PREVIOUS_STAGGER: Duration = Duration::from_millis(30);
/// Hover preview start scale (`engine.ts:186` `scale: .85`).
pub const PREVIEW_SCALE: f32 = 0.85;
/// Hover preview duration (`engine.ts:186` `.3` s `back.out(3)`).
pub const PREVIEW_DURATION: Duration = Duration::from_millis(300);
/// Hover preview stagger (`engine.ts:186` `stagger: .02`).
pub const PREVIEW_STAGGER: Duration = Duration::from_millis(20);
/// Burst particles (`engine.ts:168` `count: 6`).
pub const BURST_COUNT: usize = 6;
/// Burst travel (`engine.ts:168` `distance: 22`).
pub const BURST_DISTANCE: f32 = 22.0;
/// Burst particle size (`engine.ts:168` `size: 5`).
pub const BURST_SIZE: f32 = 5.0;
/// Caption fade out (`engine.ts:145` `.12` s).
pub const CAPTION_OUT: Duration = Duration::from_millis(120);
/// Caption fade in (`engine.ts:149` `.25` s).
pub const CAPTION_IN: Duration = Duration::from_millis(250);
/// Disabled star opacity (`star-rating.css:62-65` `opacity: .5`).
pub const DISABLED_STAR_OPACITY: f32 = 0.5;

/// The default labels for a five-star scale (`engine.ts:37`).
pub const DEFAULT_LABELS: [&str; 5] = ["Mala", "Regular", "Buena", "Muy buena", "Excelente"];

/// The web star path, ten vertices on a `0 0 24 24` viewBox (`engine.ts:36`).
const STAR_PATH: [(f32, f32); 10] = [
    (12.0, 3.2),
    (14.6, 8.6),
    (20.5, 9.4),
    (16.2, 13.5),
    (17.2, 19.4),
    (12.0, 16.6),
    (6.8, 19.4),
    (7.8, 13.5),
    (3.5, 9.4),
    (9.4, 8.6),
];

type ChangeFn = Rc<dyn Fn(f32, &mut Window, &mut App) + 'static>;

#[derive(Clone, Copy)]
struct ChooseAnim {
    start: Instant,
    /// 1-based index of the chosen star.
    target: usize,
}

#[derive(Clone, Copy)]
struct HoverAnim {
    start: Instant,
    /// Previous preview count (0 = none).
    from: usize,
    /// New preview count (1-based).
    to: usize,
}

#[derive(Clone)]
struct CaptionAnim {
    start: Instant,
    from: SharedString,
    to: SharedString,
}

#[derive(Default)]
struct StarState {
    initialized: bool,
    last_value: f32,
    last_max: usize,
    last_caption: SharedString,
    choose: Option<ChooseAnim>,
    hover_choose: Option<HoverAnim>,
    caption: Option<CaptionAnim>,
    /// 1-based preview while the pointer hovers a star.
    preview: Option<usize>,
    burst_at: Option<Instant>,
}

impl StarState {
    fn choose_running(&self, at: Instant) -> bool {
        self.choose
            .as_ref()
            .is_some_and(|a| elapsed(a.start, at) < CHOOSE_DURATION.as_secs_f32())
    }

    fn previous_running(&self, at: Instant) -> bool {
        self.choose.as_ref().is_some_and(|a| {
            let span = PREVIOUS_DURATION.as_secs_f32()
                + PREVIOUS_STAGGER.as_secs_f32() * a.target.saturating_sub(2) as f32;
            elapsed(a.start, at) < span
        })
    }

    fn hover_running(&self, at: Instant) -> bool {
        self.hover_choose.as_ref().is_some_and(|a| {
            let span = PREVIEW_DURATION.as_secs_f32()
                + PREVIEW_STAGGER.as_secs_f32() * a.to.saturating_sub(a.from + 1) as f32;
            elapsed(a.start, at) < span
        })
    }

    fn caption_running(&self, at: Instant) -> bool {
        self.caption
            .as_ref()
            .is_some_and(|a| elapsed(a.start, at) < (CAPTION_OUT + CAPTION_IN).as_secs_f32())
    }
}

fn elapsed(start: Instant, at: Instant) -> f32 {
    at.saturating_duration_since(start).as_secs_f32()
}

/// `elastic.out(1, .45)` mapped `1.45 -> 1`: the chosen star's scale at progress `t` (`0..=1`).
pub fn choose_scale(t: f32) -> f32 {
    CHOOSE_SCALE + (1.0 - CHOOSE_SCALE) * ELASTIC_WEB.solve(t.clamp(0.0, 1.0))
}

/// The chosen star's rotation in radians at progress `t` (`-12° -> 0`).
pub fn choose_rotation(t: f32) -> f32 {
    (CHOOSE_ROTATION + (0.0 - CHOOSE_ROTATION) * ELASTIC_WEB.solve(t.clamp(0.0, 1.0))).to_radians()
}

/// `back.out(3)` mapped `.8 -> 1`: a leading star's scale at progress `t`.
pub fn previous_scale(t: f32) -> f32 {
    PREVIOUS_SCALE + (1.0 - PREVIOUS_SCALE) * back_out(3.0).solve(t.clamp(0.0, 1.0))
}

/// `back.out(3)` mapped `.85 -> 1`: a previewed star's scale at progress `t`.
pub fn preview_scale(t: f32) -> f32 {
    PREVIEW_SCALE + (1.0 - PREVIEW_SCALE) * back_out(3.0).solve(t.clamp(0.0, 1.0))
}

/// How much of star `ix` (0-based) is lit when the value / preview reaches `upto`
/// (`engine.ts:120-127` `light`).
pub fn star_fill(upto: f32, ix: usize) -> f32 {
    (upto - ix as f32).clamp(0.0, 1.0)
}

/// The caption text (`engine.ts:128-134`): the label of the ceiling star, or the formatted value
/// in readonly. Uses the Spanish decimal separator, matching the kit's default language.
pub fn caption_text(value: f32, labels: &[SharedString], readonly: bool) -> String {
    if readonly {
        return format_value(value);
    }
    if value <= 0.0 {
        return String::new();
    }
    let ceiling = (value.ceil() as usize).clamp(1, usize::MAX);
    labels
        .get(ceiling.saturating_sub(1))
        .map(ToString::to_string)
        .unwrap_or_default()
}

/// `numberFormat(root, { maximumFractionDigits: 1 })` (`engine.ts:131-134`): `5` -> `"5"`,
/// `4.6` -> `"4,6"`.
pub fn format_value(value: f32) -> String {
    if (value.fract()).abs() < 1e-4 {
        format!("{}", value.round() as i32)
    } else {
        NumberFormat::ES.decimals(1).format(value as f64)
    }
}

/// The star `value` (1-based) the arrow / Home / End key moves to, like native radios plus the
/// extremes. `None` for any other key.
pub fn star_key_target(key: &str, value: usize, max: usize) -> Option<usize> {
    if max == 0 {
        return None;
    }
    let max = max.max(1);
    match key {
        "left" | "up" | "right" | "down" if value == 0 => Some(1),
        "left" | "up" => Some(if value <= 1 { max } else { value - 1 }),
        "right" | "down" => Some(if value >= max { 1 } else { value + 1 }),
        "home" => Some(1),
        "end" => Some(max),
        _ => None,
    }
}

/// The ten star vertices in window pixels, scaled, rotated and centred on `centre`.
fn placed_star(centre: Point<Pixels>, size: f32, scale: f32, rotation: f32) -> [(f32, f32); 10] {
    let (sin, cos) = rotation.sin_cos();
    STAR_PATH.map(|(x, y)| {
        let lx = (x / 24.0 - 0.5) * size * scale;
        let ly = (y / 24.0 - 0.5) * size * scale;
        (
            f32::from(centre.x) + lx * cos - ly * sin,
            f32::from(centre.y) + lx * sin + ly * cos,
        )
    })
}

fn paint_polygon(window: &mut Window, points: &[(f32, f32)], color: Rgba) {
    if points.len() < 3 {
        return;
    }
    let mut builder = gpui::PathBuilder::fill();
    builder.move_to(point(px(points[0].0), px(points[0].1)));
    for &(x, y) in &points[1..] {
        builder.line_to(point(px(x), px(y)));
    }
    builder.close();
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

/// Sutherland–Hodgman clip of a polygon against `x <= limit` (the web `clip-path` fraction).
fn clip_left(points: &[(f32, f32)], limit: f32) -> Vec<(f32, f32)> {
    let mut out = Vec::with_capacity(points.len() + 2);
    if points.is_empty() {
        return out;
    }
    let inside = |p: &(f32, f32)| p.0 <= limit;
    let intersect = |a: (f32, f32), b: (f32, f32)| {
        let dx = b.0 - a.0;
        let t = if dx.abs() < 1e-6 {
            0.0
        } else {
            (limit - a.0) / dx
        };
        (limit, a.1 + (b.1 - a.1) * t)
    };
    for i in 0..points.len() {
        let cur = points[i];
        let prev = points[(i + points.len() - 1) % points.len()];
        let (cur_in, prev_in) = (inside(&cur), inside(&prev));
        if cur_in {
            if !prev_in {
                out.push(intersect(prev, cur));
            }
            out.push(cur);
        } else if prev_in {
            out.push(intersect(prev, cur));
        }
    }
    out
}

fn mix(a: Rgba, b: Rgba, keep: f32) -> Rgba {
    let mix = |x: f32, y: f32| x * keep + y * (1.0 - keep);
    Rgba {
        r: mix(a.r, b.r),
        g: mix(a.g, b.g),
        b: mix(a.b, b.b),
        a: mix(a.a, b.a),
    }
}

/// A star rating with hover preview, half-star display in readonly mode, clear and keyboard.
///
/// ```ignore
/// StarRating::new("session", &theme, 4.0)
///     .allow_clear(true)
///     .on_change(move |value, _, cx| { /* store value */ })
/// ```
#[derive(IntoElement)]
pub struct StarRating {
    id: ElementId,
    theme: Theme,
    max: usize,
    value: f32,
    labels: Vec<SharedString>,
    star_size: f32,
    color: Rgba,
    empty_color: Option<Rgba>,
    readonly: bool,
    allow_clear: bool,
    disabled: bool,
    focusable: bool,
    label: Option<SharedString>,
    empty_label: Option<SharedString>,
    on_change: Option<ChangeFn>,
}

impl StarRating {
    /// A rating with `max = 5`, the default Mala → Excelente labels and `value` clamped to the
    /// range (`engine.ts:58-61`).
    pub fn new(id: impl Into<ElementId>, theme: &Theme, value: f32) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            max: 5,
            value,
            labels: DEFAULT_LABELS.iter().map(|s| (*s).into()).collect(),
            star_size: STAR_SIZE,
            color: rgb(0xF5B301),
            empty_color: None,
            readonly: false,
            allow_clear: false,
            disabled: false,
            focusable: true,
            label: None,
            empty_label: None,
            on_change: None,
        }
    }

    /// Number of stars (`1..=10` like `engine.ts:58`).
    #[must_use]
    pub fn max(mut self, max: usize) -> Self {
        self.max = max.clamp(1, 10);
        self
    }

    /// One text per star, shown for the chosen value (`engine.ts:59`, `:128-129`).
    #[must_use]
    pub fn labels<S: Into<SharedString>>(mut self, labels: impl IntoIterator<Item = S>) -> Self {
        self.labels = labels.into_iter().map(Into::into).collect();
        self
    }

    /// Star size in pixels (`--mk-star-size`, default 32).
    #[must_use]
    pub fn star_size(mut self, size: f32) -> Self {
        self.star_size = size.max(8.0);
        self
    }

    /// Full-star colour (`--mk-star-color`, default `#f5b301`).
    #[must_use]
    pub fn color(mut self, color: Rgba) -> Self {
        self.color = color;
        self
    }

    /// Empty-star colour (default `theme.colors.surface_4`, `--mk-star-empty`).
    #[must_use]
    pub fn empty_color(mut self, color: Rgba) -> Self {
        self.empty_color = Some(color);
        self
    }

    /// Draws a fixed value (fractions included) as an image, with no interaction (`engine.ts:78-86`).
    #[must_use]
    pub fn readonly(mut self, readonly: bool) -> Self {
        self.readonly = readonly;
        self
    }

    /// Clicking the chosen star clears the rating (`engine.ts:193-205`).
    #[must_use]
    pub fn allow_clear(mut self, allow_clear: bool) -> Self {
        self.allow_clear = allow_clear;
        self
    }

    /// Dims the stars and ignores the pointer and the keyboard (`star-rating.css:62-65`).
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Keyboard focus (one Tab stop, arrows move and select); on by default.
    #[must_use]
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// Accessible name of the group (also used by the layout probe).
    #[must_use]
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Text shown in the caption slot while nothing is rated (the web leaves it empty; a host that
    /// wants a "Sin valorar" legend in the same row uses this instead of a line under the stars).
    #[must_use]
    pub fn empty_label(mut self, label: impl Into<SharedString>) -> Self {
        self.empty_label = Some(label.into());
        self
    }

    /// Called with the new value (0 to `max`) on click or keyboard.
    #[must_use]
    pub fn on_change(mut self, f: impl Fn(f32, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for StarRating {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        crate::ensure_init(cx);
        let theme = self.theme;
        let c = theme.colors;
        let ty = theme.typography;
        let max = self.max.max(1);
        let value = self.value.clamp(0.0, max as f32);
        let interactive = !self.readonly && !self.disabled;
        let focusable = interactive && self.focusable;
        let star_size = self.star_size;
        let hit = if self.readonly {
            star_size
        } else {
            star_size + STAR_HIT_PADDING
        };
        let at = now();

        let state_id = ElementId::NamedChild(
            Box::new(self.id.clone()),
            SharedString::new_static("star-rating-state"),
        );
        let state = window.use_keyed_state(state_id, cx, |_, _| StarState::default());

        // The caption text at rest (or after the current fade).
        let readonly = self.readonly;
        let labels = self.labels.clone();
        let desired_caption: SharedString = if !readonly && value <= 0.0 {
            self.empty_label
                .clone()
                .unwrap_or_else(|| caption_text(value, &labels, readonly).into())
        } else {
            caption_text(value, &labels, readonly).into()
        };

        state.update(cx, |st, _| {
            if self.readonly || self.disabled {
                st.preview = None;
                st.hover_choose = None;
            }
            if !st.initialized || st.last_max != max {
                st.initialized = true;
                st.last_max = max;
                st.last_value = value;
                st.last_caption = desired_caption.clone();
                st.choose = None;
                st.hover_choose = None;
                st.caption = None;
                st.burst_at = None;
                return;
            }
            if value != st.last_value {
                let chosen = value.round() as usize;
                if !readonly && chosen >= 1 && !motion::reduced_motion() {
                    let start = now();
                    st.choose = Some(ChooseAnim {
                        start,
                        target: chosen,
                    });
                    st.burst_at = Some(start);
                } else {
                    st.choose = None;
                    st.burst_at = None;
                }
                st.last_value = value;
            }
            if st.last_caption != desired_caption {
                if readonly || motion::reduced_motion() || st.last_caption.is_empty() {
                    st.caption = None;
                } else {
                    st.caption = Some(CaptionAnim {
                        start: now(),
                        from: st.last_caption.clone(),
                        to: desired_caption.clone(),
                    });
                }
                st.last_caption = desired_caption.clone();
            }
            if !st.caption_running(at) {
                st.caption = None;
            }
        });

        let (preview, choose, hover_choose, caption_anim) = {
            let st = state.read(cx);
            (st.preview, st.choose, st.hover_choose, st.caption.clone())
        };
        let choose_running = state.read(cx).choose_running(at);
        let previous_running = state.read(cx).previous_running(at);
        let hover_running = state.read(cx).hover_running(at);
        let caption_running = state.read(cx).caption_running(at);
        if (choose_running || previous_running || hover_running || caption_running)
            && !motion::reduced_motion()
        {
            motion::request_frame(window);
        }

        let upto = preview.map_or(value, |p| p as f32);
        let empty_color = self.empty_color.unwrap_or(c.surface_4);
        let full_color = if preview.is_some() {
            mix(self.color, rgb(0xFFFFFF), PREVIEW_MIX)
        } else {
            self.color
        };
        let ring = theme.focus_ring();

        // One Tab stop: the chosen star, or the first while nothing is chosen.
        let selected = value.round() as usize;
        let tab_ix = if (1..=max).contains(&selected) {
            selected - 1
        } else {
            0
        };
        let mut handles: Vec<Option<gpui::FocusHandle>> = Vec::with_capacity(max);
        let mut stars: Vec<gpui::AnyElement> = Vec::with_capacity(max);

        for ix in 0..max {
            let star_id = ElementId::NamedChild(
                Box::new(self.id.clone()),
                SharedString::from(format!("star-{ix}")),
            );
            let handle = focusable.then(|| {
                let h = focus::handle(window, cx, &star_id);
                h.clone().tab_stop(ix == tab_ix);
                h
            });
            handles.push(handle.clone());

            let fill = star_fill(upto, ix);
            let (mut scale, mut rotation) = (1.0_f32, 0.0_f32);
            if let Some(anim) = choose {
                let target = anim.target.saturating_sub(1);
                let t = elapsed(anim.start, at);
                if ix == target {
                    let p = (t / CHOOSE_DURATION.as_secs_f32()).clamp(0.0, 1.0);
                    scale = choose_scale(p);
                    rotation = choose_rotation(p);
                } else if ix < target {
                    let delay = PREVIOUS_STAGGER.as_secs_f32() * ix as f32;
                    let p = ((t - delay) / PREVIOUS_DURATION.as_secs_f32()).clamp(0.0, 1.0);
                    scale = previous_scale(p);
                }
            }
            if let Some(anim) = hover_choose
                && ix >= anim.from
                && ix < anim.to
            {
                let delay = PREVIEW_STAGGER.as_secs_f32() * (ix - anim.from) as f32;
                let p = ((elapsed(anim.start, at) - delay) / PREVIEW_DURATION.as_secs_f32())
                    .clamp(0.0, 1.0);
                scale *= preview_scale(p);
            }

            let star_colour = full_color;
            let draw = canvas(
                move |_, _, _| (),
                move |bounds: Bounds<Pixels>, (), window, _| {
                    let centre = bounds.center();
                    let placed = placed_star(centre, star_size, scale, rotation);
                    paint_polygon(window, &placed, empty_color);
                    if fill > 0.0 {
                        if fill >= 1.0 {
                            paint_polygon(window, &placed, star_colour);
                        } else {
                            let half = star_size * 0.5;
                            let limit = f32::from(bounds.center().x) - half + star_size * fill;
                            let clipped = clip_left(&placed, limit);
                            paint_polygon(window, &clipped, star_colour);
                        }
                    }
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full();

            let mut star = div()
                .id(star_id.clone())
                .relative()
                .flex_none()
                .size(px(hit))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .child(draw);

            if interactive {
                let hover_state = state.clone();
                star = star.cursor_pointer().on_hover(move |inside, window, cx| {
                    let changed = hover_state.update(cx, |st, _| {
                        if *inside {
                            let to = ix + 1;
                            if st.preview == Some(to) {
                                return false;
                            }
                            let from = st.preview.unwrap_or(0);
                            st.preview = Some(to);
                            if to > from && !motion::reduced_motion() {
                                st.hover_choose = Some(HoverAnim {
                                    start: now(),
                                    from,
                                    to,
                                });
                            }
                            true
                        } else if st.preview == Some(ix + 1) {
                            st.preview = None;
                            true
                        } else {
                            false
                        }
                    });
                    if changed {
                        window.refresh();
                    }
                });
                let click_handle = handle.clone();
                let click_cb = self.on_change.clone();
                let clearance = self.allow_clear;
                let current = selected;
                star = star.on_click(move |_: &ClickEvent, window, cx| {
                    if let Some(h) = &click_handle {
                        window.focus(h);
                    }
                    // The web captures the value on pointerdown so a second click on the chosen
                    // star clears it (`engine.ts:193-205`).
                    let chosen = ix + 1;
                    let next = if clearance && current == chosen {
                        0.0
                    } else if current != chosen {
                        chosen as f32
                    } else {
                        return;
                    };
                    if let Some(cb) = &click_cb {
                        cb(next, window, cx);
                    }
                });
            }

            // The burst rides on the chosen star only (`engine.ts:168`).
            if let Some(burst_at) = state.read(cx).burst_at
                && ix + 1 == selected
                && !self.readonly
            {
                star = star.child(
                    Burst::new(self.color)
                        .count(BURST_COUNT)
                        .distance(px(BURST_DISTANCE))
                        .size(px(BURST_SIZE))
                        .started(burst_at),
                );
            }

            let star = focus::wire(
                star,
                handle,
                &star_id,
                if self.readonly {
                    star_size / 2.0
                } else {
                    hit / 2.0
                },
                ring,
            );
            stars.push(star.into_any_element());
        }

        let mut row = div()
            .flex()
            .flex_row()
            .items_center()
            .flex_none()
            .gap(px(STAR_GAP))
            .children(stars);

        if self.disabled && !self.readonly {
            row = row.opacity(DISABLED_STAR_OPACITY).cursor_not_allowed();
        }

        let caption = caption_element(&theme, readonly, &desired_caption, caption_anim, at);

        let root = div()
            .id(self.id.clone())
            .flex()
            .flex_row()
            .items_center()
            .gap(px(CAPTION_GAP))
            .font_family(ty.ui_family)
            .text_color(c.text)
            .child(row)
            .child(caption);

        // Keyboard on the focused star, bubbling to the group root.
        let root = if focusable && max > 1 {
            let cb = self.on_change.clone();
            let targets = handles.clone();
            let current = selected;
            root.on_key_down(move |ev: &KeyDownEvent, window, cx| {
                let m = ev.keystroke.modifiers;
                if m.control || m.alt || m.platform || m.function {
                    return;
                }
                if let Some(next) = star_key_target(ev.keystroke.key.as_str(), current, max) {
                    cx.stop_propagation();
                    if next != current {
                        if let Some(Some(h)) = targets.get(next.saturating_sub(1)) {
                            window.focus(h);
                        }
                        if let Some(cb) = &cb {
                            cb(next as f32, window, cx);
                        }
                    }
                }
            })
        } else {
            root
        };

        mark(
            root,
            BoxKind::Widget,
            self.label
                .map(|l| l.to_string())
                .unwrap_or_else(|| "star-rating".to_string()),
            false,
        )
    }
}

/// The caption box: the numeric value in readonly, the label otherwise, with the swap fade.
fn caption_element(
    theme: &Theme,
    readonly: bool,
    current: &SharedString,
    anim: Option<CaptionAnim>,
    at: Instant,
) -> gpui::Div {
    let c = theme.colors;
    let ty = theme.typography;
    let base = div()
        .flex_none()
        .min_w(px(CAPTION_MIN_WIDTH))
        .h(px(20.0))
        .font_family(ty.ui_family)
        .text_size(px(CAPTION_FONT_SIZE))
        .font_weight(FontWeight::MEDIUM)
        .text_color(c.muted)
        .whitespace_nowrap();
    let text_layer = |text: SharedString, alpha: f32, dy: f32| {
        div()
            .absolute()
            .left(px(0.0))
            .top(px(dy))
            .opacity(alpha)
            .whitespace_nowrap()
            .child(text)
    };
    let Some(anim) = anim.filter(|_| !readonly) else {
        return base.child(div().child(current.clone()));
    };
    let t = elapsed(anim.start, at);
    let out = CAPTION_OUT.as_secs_f32();
    if t < out {
        let p = (t / out).clamp(0.0, 1.0);
        base.child(text_layer(anim.from, 1.0 - p, -3.0 * p))
    } else {
        let p = ((t - out) / CAPTION_IN.as_secs_f32()).clamp(0.0, 1.0);
        base.child(text_layer(anim.to, p, 3.0 * (1.0 - p)))
    }
}

/// Re-exported for the doc tests / callers that tune the spring.
pub type StarElastic = ElasticOut;

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{Context, Render, TestAppContext, Window, div, px};
    use mk_theme::Theme;

    use super::*;
    use crate::motion::Burst as MotionBurst;
    use crate::motion::testing::{
        self, FrameProbe, freeze_clock, reduced_motion_override, render_frame, settle,
    };
    use crate::testing::{bounds_of, click_id, open_window, press};

    const MS: fn(u64) -> Duration = Duration::from_millis;

    #[test]
    fn constants_match_the_web() {
        assert_eq!(STAR_SIZE, 32.0);
        assert_eq!(STAR_HIT_PADDING, 8.0);
        assert!((STAR_GAP - 2.4).abs() < 1e-6);
        assert_eq!(CAPTION_GAP, 12.0);
        assert_eq!(CAPTION_MIN_WIDTH, 88.0);
        assert_eq!(CAPTION_FONT_SIZE, 15.0);
        assert_eq!(CHOOSE_SCALE, 1.45);
        assert_eq!(CHOOSE_ROTATION, -12.0);
        assert_eq!(CHOOSE_DURATION, MS(800));
        assert_eq!(PREVIOUS_SCALE, 0.8);
        assert_eq!(PREVIOUS_DURATION, MS(400));
        assert_eq!(PREVIOUS_STAGGER, MS(30));
        assert_eq!(PREVIEW_SCALE, 0.85);
        assert_eq!(PREVIEW_DURATION, MS(300));
        assert_eq!(PREVIEW_STAGGER, MS(20));
        assert_eq!(BURST_COUNT, 6);
        assert_eq!(BURST_DISTANCE, 22.0);
        assert_eq!(BURST_SIZE, 5.0);
    }

    #[test]
    fn choose_spring_starts_at_145_and_twelve_degrees() {
        let _r = reduced_motion_override(false);
        assert!((choose_scale(0.0) - CHOOSE_SCALE).abs() < 1e-5);
        assert!((choose_rotation(0.0) - (-12.0_f32).to_radians()).abs() < 1e-5);
        assert!((choose_scale(1.0) - 1.0).abs() < 1e-5);
        assert!(choose_rotation(1.0).abs() < 1e-5);
        // The web elastic overshoots above 1 between the start and the end (smaller than start).
        let mid = choose_scale(0.25);
        assert!(mid < 1.4 && mid > 0.9, "{mid}");
        assert!((previous_scale(1.0) - 1.0).abs() < 1e-5);
        assert!((preview_scale(1.0) - 1.0).abs() < 1e-5);
    }

    #[test]
    fn lighting_and_fractions_follow_the_web() {
        assert_eq!(star_fill(3.0, 0), 1.0);
        assert_eq!(star_fill(3.0, 2), 1.0);
        assert_eq!(star_fill(3.0, 3), 0.0);
        // Readonly fractions light the last star partially (`engine.ts:121-126`).
        assert!((star_fill(4.5, 4) - 0.5).abs() < 1e-6);
        assert_eq!(caption_text(0.0, &default(), false), "");
        assert_eq!(caption_text(4.0, &default(), false), "Muy buena");
        assert_eq!(caption_text(5.0, &default(), false), "Excelente");
        assert_eq!(caption_text(4.6, &default(), true), "4,6");
        assert_eq!(caption_text(5.0, &default(), true), "5");
    }

    fn default() -> Vec<SharedString> {
        DEFAULT_LABELS.iter().map(|s| (*s).into()).collect()
    }

    #[test]
    fn keyboard_moves_with_wrapping_and_extremes() {
        assert_eq!(star_key_target("left", 1, 5), Some(5));
        assert_eq!(star_key_target("right", 5, 5), Some(1));
        assert_eq!(star_key_target("right", 2, 5), Some(3));
        assert_eq!(star_key_target("down", 3, 5), Some(4));
        assert_eq!(star_key_target("up", 3, 5), Some(2));
        assert_eq!(star_key_target("home", 4, 5), Some(1));
        assert_eq!(star_key_target("end", 2, 5), Some(5));
        assert_eq!(star_key_target("right", 0, 5), Some(1));
        assert_eq!(star_key_target("enter", 2, 5), None);
    }

    #[test]
    fn star_polygon_is_the_web_path() {
        let centre = gpui::point(px(100.0), px(100.0));
        let placed = placed_star(centre, 24.0, 1.0, 0.0);
        // The path on a 24 px box maps exactly to its vertices.
        assert!((placed[0].0 - 100.0).abs() < 1e-4 && (placed[0].1 - 91.2).abs() < 1e-4);
        assert!((placed[2].0 - 108.5).abs() < 1e-4 && (placed[2].1 - 97.4).abs() < 1e-4);
        // Rotating -90 degrees (screen space) maps the top vertex to the left of the centre.
        let rotated = placed_star(centre, 24.0, 1.0, -std::f32::consts::FRAC_PI_2);
        assert!(rotated[0].0 < 100.0 && (rotated[0].1 - 100.0).abs() < 1e-3);
    }

    #[test]
    fn clip_left_keeps_the_filled_half() {
        let square = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
        let half = clip_left(&square, 0.0);
        assert_eq!(half.len(), 4);
        assert!(half.iter().all(|p| p.0 <= 0.0));
        assert!(clip_left(&square, -2.0).is_empty());
        assert_eq!(clip_left(&square, 2.0).len(), 4);
    }

    struct Host {
        theme: Theme,
        value: f32,
        readonly: bool,
        disabled: bool,
        allow_clear: bool,
        changes: Rc<Cell<u32>>,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let entity = cx.entity();
            let changes = self.changes.clone();
            div().w(px(420.0)).p(px(12.0)).child(
                StarRating::new("stars-test", &self.theme, self.value)
                    .readonly(self.readonly)
                    .disabled(self.disabled)
                    .allow_clear(self.allow_clear)
                    .on_change(move |value, _, cx| {
                        changes.set(changes.get() + 1);
                        entity.update(cx, |this, cx| {
                            this.value = value;
                            cx.notify();
                        });
                    }),
            )
        }
    }

    fn open(cx: &mut TestAppContext) -> (gpui::Entity<Host>, &mut gpui::VisualTestContext) {
        open_window(cx, |_, _| Host {
            theme: Theme::dark(),
            value: 2.0,
            readonly: false,
            disabled: false,
            allow_clear: false,
            changes: Rc::new(Cell::new(0)),
        })
    }

    #[gpui::test]
    fn click_selects_and_settles_to_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open(cx);
        testing::assert_idle(vcx);

        let probe = FrameProbe::start();
        click_id(vcx, "stars-test-star-4");
        assert_eq!(view.read_with(vcx, |h, _| h.value), 5.0);
        assert!(probe.requested() > 0, "the chosen star springs and bursts");
        assert!(view.read_with(vcx, |h, _| h.changes.get()) >= 1);

        settle(vcx);
        testing::assert_idle(vcx);
        // The burst is 680 ms; after settling nothing asks for frames.
        let probe = FrameProbe::start();
        render_frame(vcx);
        probe.assert_none("settled star rating");
    }

    #[gpui::test]
    fn keyboard_and_clear_follow_the_web(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open(cx);
        testing::assert_idle(vcx);

        // The chosen star is the Tab stop.
        press(vcx, "tab end");
        assert_eq!(view.read_with(vcx, |h, _| h.value), 5.0);
        press(vcx, "right");
        assert_eq!(view.read_with(vcx, |h, _| h.value), 1.0);
        press(vcx, "left");
        assert_eq!(view.read_with(vcx, |h, _| h.value), 5.0);
        press(vcx, "home");
        assert_eq!(view.read_with(vcx, |h, _| h.value), 1.0);
        settle(vcx);
        testing::assert_idle(vcx);

        // Allow clear: clicking the chosen star clears it; the caption falls back to empty.
        view.update(vcx, |h, cx| {
            h.allow_clear = true;
            cx.notify();
        });
        render_frame(vcx);
        click_id(vcx, "stars-test-star-0");
        assert_eq!(view.read_with(vcx, |h, _| h.value), 0.0);
        settle(vcx);
        testing::assert_idle(vcx);
    }

    #[gpui::test]
    fn hover_previews_and_leave_restores(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (_view, vcx) = open(cx);
        testing::assert_idle(vcx);
        let third = bounds_of(vcx, "stars-test-star-2").expect("star 2");
        let probe = FrameProbe::start();
        vcx.simulate_mouse_move(third.center(), None, gpui::Modifiers::none());
        render_frame(vcx);
        assert!(probe.requested() > 0, "hover preview cascades");
        settle(vcx);
        testing::assert_idle(vcx);
    }

    #[gpui::test]
    fn reduced_motion_and_readonly_are_still(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let (view, vcx) = open(cx);
        testing::assert_idle(vcx);
        let probe = FrameProbe::start();
        click_id(vcx, "stars-test-star-3");
        assert_eq!(view.read_with(vcx, |h, _| h.value), 4.0);
        render_frame(vcx);
        probe.assert_none("reduced motion snaps");
        testing::assert_idle(vcx);

        // Readonly draws a fractional value and ignores the pointer/keyboard.
        view.update(vcx, |h, cx| {
            h.readonly = true;
            h.value = 4.6;
            cx.notify();
        });
        render_frame(vcx);
        click_id(vcx, "stars-test-star-0");
        assert_eq!(view.read_with(vcx, |h, _| h.value), 4.6);
        testing::assert_idle(vcx);
    }

    #[gpui::test]
    fn disabled_ignores_pointer(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let (view, vcx) = open(cx);
        view.update(vcx, |h, cx| {
            h.disabled = true;
            cx.notify();
        });
        render_frame(vcx);
        click_id(vcx, "stars-test-star-4");
        assert_eq!(view.read_with(vcx, |h, _| h.value), 2.0);
    }

    #[gpui::test]
    fn empty_label_fills_the_caption_slot_in_one_row(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        struct EmptyHost;
        impl Render for EmptyHost {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().w(px(420.0)).p(px(12.0)).child(
                    StarRating::new("stars-empty", &Theme::dark(), 0.0).empty_label("Sin valorar"),
                )
            }
        }
        let (_, vcx) = open_window(cx, |_, _| EmptyHost);
        gpui::text_probe::start();
        vcx.update(|window, _| window.refresh());
        vcx.run_until_parked();
        let texts = gpui::text_probe::take();
        let caption = texts
            .iter()
            .find(|t| t.text == "Sin valorar")
            .expect("the empty label fills the caption slot");
        assert_eq!(caption.rows, 1, "the caption never turns into a column");
    }

    // Keeps the motion-burst import used for the constant cross-check without duplicating it.
    #[test]
    fn burst_defaults_match_the_component() {
        let b = MotionBurst::new(rgb(0xF5B301)).count(BURST_COUNT);
        assert_eq!(b.dot_count(), BURST_COUNT * 2);
    }
}
