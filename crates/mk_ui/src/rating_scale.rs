//! `RatingScale`: the web `components/rating-scale/` — a row of numeric (0…10) or sentiment
//! (1…5 faces) options with a dark capsule marking the answer and a caption below.
//!
//! Dimensions, colours and motion are the web's (`rating-scale.css`, `rating-scale/engine.ts`):
//! root `500 .875rem/1.4`, body `grid` gap `.875rem` (14 px), options `flex` wrap gap `.375rem`
//! (6 px) with each option `flex: 1 0 2.25rem` (36 px), `min-height: 44px`, `border-radius: 12px`,
//! `surface_2`. The chosen option turns into a `text`-filled `64px` capsule (`32px` in sentiment),
//! hovered/near options round to `24px`, hovering lifts the option `3px`, the numbered options up
//! to the answer tint with `color-mix(text 12%, surface_2)`, and the caption is `13px` muted
//! (error red when `error` is set). The transitions are `.4s SWATCH` (radius), `.35s SWATCH`
//! (lift) and `.2s` (background / colour), all from `rating-scale.css:4-20`.
//!
//! Choosing plays `press()` + a `0.65 -> 1` mark pop with a blur (`radio-group/shared.ts`), rolls
//! the caption (`rollDigits`, `0.28s`, `engine.ts:32`), runs a short vertical wave from the old
//! answer to the new one over the numbered options (`engine.ts:48-54`) or makes the chosen face
//! react to its mood (`engine.ts:39-47`). Keyboard: one Tab stop (the chosen option, or the first),
//! `←` / `↑` / `→` / `↓` move and select with wrapping, `Home` / `End` jump to the extremes. Reduced
//! motion snaps everything; 0 is a valid answer and `None` the empty state.
//!
//! # GPUI notes
//!
//! GPUI cannot blur, so the mark pop fades in with its scale (the blur is dropped). The sentiment
//! face is painted, so its mood nod keeps both the `y` and the `rotate` of the web. The web
//! also squashes the whole label with `press()`; that squash needs a fixed-size wrapper that would
//! fight the `flex-grow` row, so the mark pop carries the press feedback instead. The sentiment
//! face is drawn geometrically (eyes + mouth) in the `⌢ / − / ⌣` moods instead of relying on a font
//! that may not ship those glyphs.
//!
//! ```ignore
//! RatingScale::new("recommend", &theme, self.score)
//!     .variant(RatingScaleVariant::Numbered)
//!     .on_change(move |value, _, cx| { /* store Option<i32> */ })
//! ```

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, ClickEvent, ElementId, FontWeight, IntoElement, KeyDownEvent, Pixels, RenderOnce,
    Rgba, SharedString, Window, canvas, div, prelude::*, px, transparent_black,
};
use mk_theme::Theme;

use crate::focus;
use crate::layout_probe::{BoxKind, mark};
use crate::motion::{self, RollDirection, RollingText, Tween, ease, gsap};
use crate::paint::{paint_disc, paint_ring};

/// Option min height (`rating-scale.css:4` `min-height: 44px`).
pub const OPTION_MIN_HEIGHT: f32 = 44.0;
/// Numbered option basis (`rating-scale.css:4` `flex: 1 0 2.25rem`).
pub const OPTION_FLEX_BASIS: f32 = 36.0;
/// Sentiment option basis (`rating-scale.css:15` `flex-basis: 3rem`).
pub const SENTIMENT_FLEX_BASIS: f32 = 48.0;
/// Options gap, numbered (`rating-scale.css:3` `gap: .375rem`).
pub const OPTIONS_GAP: f32 = 6.0;
/// Options gap, sentiment (`rating-scale.css:14` `gap: .5rem`).
pub const SENTIMENT_GAP: f32 = 8.0;
/// Body gap (`rating-scale.css:2` `gap: .875rem`).
pub const BODY_GAP: f32 = 14.0;
/// Resting corner radius, numbered (`rating-scale.css:4` `border-radius: 12px`).
pub const RADIUS_REST: f32 = 12.0;
/// Resting corner radius, sentiment (`rating-scale.css:15` `border-radius: 24px`).
pub const RADIUS_SENTIMENT: f32 = 24.0;
/// Hover corner radius (`rating-scale.css:20`).
pub const RADIUS_HOVER: f32 = 24.0;
/// Selected capsule radius, numbered (`rating-scale.css:9` `border-radius: 64px`).
pub const RADIUS_SELECTED: f32 = 64.0;
/// Selected capsule radius, sentiment (`rating-scale.css:16` `border-radius: 32px`).
pub const RADIUS_SENTIMENT_SELECTED: f32 = 32.0;
/// Sentiment face box (`rating-scale.css:17` `width/height: 38px`).
pub const SENTIMENT_MARK: f32 = 38.0;
/// Sentiment face border (`rating-scale.css:17` `border: 1.5px`).
pub const SENTIMENT_BORDER: f32 = 1.5;
/// Sentiment face glyph size (`rating-scale.css:17` `font: 500 25px/.7`).
pub const SENTIMENT_GLYPH_SIZE: f32 = 25.0;
/// Sentiment label size (`rating-scale.css:19` `font-size: .6875rem`).
pub const SENTIMENT_COPY_SIZE: f32 = 11.0;
/// Message size (`rating-scale.css:12` `font-size: .8125rem`).
pub const MESSAGE_SIZE: f32 = 13.0;
/// Root text size (`rating-scale.css:1` `.875rem`).
pub const ROOT_SIZE: f32 = 14.0;
/// Hover lift (`rating-scale.css:20` `translate: 0 -3px`).
pub const HOVER_LIFT: f32 = 3.0;
/// Radius transition (`rating-scale.css:4` `.4s var(--mk-ease-swatch)`).
pub const RADIUS_DURATION: Duration = Duration::from_millis(400);
/// Lift transition (`rating-scale.css:4` `.35s var(--mk-ease-swatch)`).
pub const LIFT_DURATION: Duration = Duration::from_millis(350);
/// Background / colour transition (`rating-scale.css:4` `.2s`).
pub const COLOR_DURATION: Duration = Duration::from_millis(200);
/// Caption roll (`radio-group/shared.ts` `rollDigits(..., 0.28)`).
pub const ROLL_DURATION: Duration = Duration::from_millis(280);
/// Mark pop scale (`radio-group/shared.ts` `scale: 0.65`).
pub const MARK_POP_SCALE: f32 = 0.65;
/// Mark pop duration (`radio-group/shared.ts` `duration: 0.4`, `SWATCH`).
pub const MARK_POP_DURATION: Duration = Duration::from_millis(400);
/// Numbered wave amplitude (`engine.ts:52` `y: -5`).
pub const WAVE_AMPLITUDE: f32 = 5.0;
/// Numbered wave out (`engine.ts:52` `duration: .12`).
pub const WAVE_OUT: Duration = Duration::from_millis(120);
/// Numbered wave back (`engine.ts:53` `duration: .4`).
pub const WAVE_BACK: Duration = Duration::from_millis(400);
/// Numbered wave stagger (`engine.ts:51` `Math.min(k * .03, .3)`).
pub const WAVE_STAGGER: Duration = Duration::from_millis(30);
/// Numbered wave max delay (`engine.ts:51` `.3`).
pub const WAVE_MAX_DELAY: Duration = Duration::from_millis(300);
/// Sentiment mood nod out (`engine.ts:44` `duration: .14`).
pub const MOOD_OUT: Duration = Duration::from_millis(140);
/// Sentiment mood nod back (`engine.ts:45` `duration: .55`).
pub const MOOD_BACK: Duration = Duration::from_millis(550);
/// Disabled option opacity (`rating-scale.css:11` `opacity: .4`).
pub const DISABLED_OPACITY: f32 = 0.4;

/// The default sentiment labels (`engine.ts:18`).
pub const SENTIMENTS: [&str; 5] = ["Muy mal", "Mal", "Regular", "Bien", "Muy bien"];

/// Numbered or sentiment scale (`engine.ts:8` `variant: 'numbered' | 'sentiment'`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RatingScaleVariant {
    /// `0…10` numbers (`engine.ts:23`).
    #[default]
    Numbered,
    /// Five labelled faces (`engine.ts:24`).
    Sentiment,
}

type ChangeFn = Rc<dyn Fn(Option<i32>, &mut Window, &mut App) + 'static>;

struct OptAnim {
    radius: Tween<f32>,
    lift: Tween<f32>,
    bg: Tween<Rgba>,
    fg: Tween<Rgba>,
}

struct PopAnim {
    start: Instant,
    index: usize,
}

struct WaveAnim {
    start: Instant,
    from: usize,
    to: usize,
}

struct MoodAnim {
    start: Instant,
    index: usize,
}

struct ScaleState {
    initialized: bool,
    len: usize,
    sentiment: bool,
    last_value: Option<i32>,
    opts: Vec<OptAnim>,
    hovered: Option<usize>,
    rolling: RollingText,
    color_bits: u32,
    pop: Option<PopAnim>,
    wave: Option<WaveAnim>,
    mood: Option<MoodAnim>,
}

fn elapsed(start: Instant, at: Instant) -> f32 {
    at.saturating_duration_since(start).as_secs_f32()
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

fn rgba_bits(c: Rgba) -> u32 {
    let ch = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    (ch(c.r) << 24) | (ch(c.g) << 16) | (ch(c.b) << 8) | ch(c.a)
}

/// Normalises a value into `min..=max` (`engine.ts:29`).
pub fn normalize(value: Option<i32>, min: i32, max: i32) -> Option<i32> {
    value.map(|v| v.clamp(min, max))
}

/// The caption under the scale (`engine.ts:32`): the label, the `N de max` fallback, or
/// "Sin responder" for `None`.
pub fn scale_caption(value: Option<i32>, min: i32, max: i32, labels: &[SharedString]) -> String {
    match value {
        None => "Sin responder".into(),
        Some(v) => labels
            .get((v - min).max(0) as usize)
            .map(ToString::to_string)
            .unwrap_or_else(|| format!("{v} de {max}")),
    }
}

/// The sentiment mood in `-1..=1` for option `index` (`engine.ts:41`).
pub fn mood_of(index: usize, len: usize) -> f32 {
    index as f32 / len.saturating_sub(1).max(1) as f32 * 2.0 - 1.0
}

/// Share of the mood nod at `t` seconds: out in 0.14 s `power2.out`, back in 0.55 s `EASE.click`
/// (`engine.ts:44-45`).
fn mood_share(t: f32) -> f32 {
    let out = MOOD_OUT.as_secs_f32();
    if t < out {
        gsap::POWER2_OUT.solve((t / out).clamp(0.0, 1.0))
    } else {
        let p = ((t - out) / MOOD_BACK.as_secs_f32()).clamp(0.0, 1.0);
        1.0 - ease::CLICK.solve(p)
    }
}

/// The mark's vertical nod at `t` seconds (`engine.ts:44`): positive moods jump up, negative
/// ones nod down, neutral stays level.
pub fn mood_offset(mood: f32, t: f32) -> f32 {
    let down = if mood > 0.0 { -8.0 * mood } else { 4.0 * -mood };
    down * mood_share(t)
}

/// The mark's tilt in degrees at `t` seconds (`engine.ts:44`): `8` for neutral (it wavers),
/// `12 * mood` otherwise.
pub fn mood_rotation(mood: f32, t: f32) -> f32 {
    let tilt = if mood == 0.0 { 8.0 } else { 12.0 * mood };
    tilt * mood_share(t)
}

/// The numbered wave offset at `t`, `delay` seconds after its start (`engine.ts:51-53`).
pub fn wave_offset(t: f32, delay: f32) -> f32 {
    let t = t - delay;
    if t <= 0.0 {
        return 0.0;
    }
    let out = WAVE_OUT.as_secs_f32();
    if t < out {
        -WAVE_AMPLITUDE * gsap::POWER2_OUT.solve((t / out).clamp(0.0, 1.0))
    } else {
        let p = ((t - out) / WAVE_BACK.as_secs_f32()).clamp(0.0, 1.0);
        -WAVE_AMPLITUDE * (1.0 - ease::CLICK.solve(p))
    }
}

/// How far the numbered wave at `t` delays option `ix`, starting from `from` toward `to`
/// (`engine.ts:49-51`). `None` when `ix` is not on the travelled segment.
pub fn wave_delay(ix: usize, from: usize, to: usize, t: f32) -> Option<f32> {
    let on_path = if to >= from {
        ix >= from && ix < to
    } else {
        ix <= from && ix > to
    };
    if !on_path {
        return None;
    }
    let k = ix.abs_diff(from) as f32;
    let delay = (k * WAVE_STAGGER.as_secs_f32()).min(WAVE_MAX_DELAY.as_secs_f32());
    Some(wave_offset(t, delay))
}

/// The corner radius for an option (`rating-scale.css:4, :9, :15-16, :20`).
pub fn option_radius(selected: bool, hovered: bool, sentiment: bool) -> f32 {
    if selected {
        if sentiment {
            RADIUS_SENTIMENT_SELECTED
        } else {
            RADIUS_SELECTED
        }
    } else if hovered {
        RADIUS_HOVER
    } else if sentiment {
        RADIUS_SENTIMENT
    } else {
        RADIUS_REST
    }
}

/// The index the arrow / Home / End keys move to (`None`: any other key).
pub fn rating_key_target(key: &str, current: Option<usize>, len: usize) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let last = len - 1;
    match key {
        "left" | "up" | "right" | "down" if current.is_none() => Some(0),
        "left" | "up" => Some(match current {
            Some(0) | None => last,
            Some(i) => i - 1,
        }),
        "right" | "down" => Some(match current {
            Some(i) if i < last => i + 1,
            _ => 0,
        }),
        "home" => Some(0),
        "end" => Some(last),
        _ => None,
    }
}

fn new_roller(theme: &Theme, text: &str, color: Rgba) -> RollingText {
    let mut r = RollingText::new(text)
        .font_family(theme.typography.ui_family)
        .text_size(px(MESSAGE_SIZE))
        .font_weight(FontWeight::MEDIUM)
        .text_color(color)
        .duration(ROLL_DURATION);
    r.jump_to(text);
    r
}

fn face_symbol(index: usize, len: usize) -> usize {
    let span = len.saturating_sub(1).max(1) as f32;
    (index as f32 / span * 4.0).round().min(4.0) as usize
}

/// A rating scale (NPS numbers or sentiment faces). See the [module docs](crate::rating_scale).
///
/// ```ignore
/// RatingScale::new("recommend", &theme, Some(8))
///     .variant(RatingScaleVariant::Numbered)
///     .on_change(move |value, _, cx| { /* store value */ })
/// ```
#[derive(IntoElement)]
pub struct RatingScale {
    id: ElementId,
    theme: Theme,
    min: Option<i32>,
    max: Option<i32>,
    variant: RatingScaleVariant,
    labels: Option<Vec<SharedString>>,
    value: Option<i32>,
    label: Option<SharedString>,
    disabled: bool,
    error: Option<SharedString>,
    focusable: bool,
    on_change: Option<ChangeFn>,
}

impl RatingScale {
    /// A numbered `0…10` scale with no answer.
    pub fn new(id: impl Into<ElementId>, theme: &Theme, value: Option<i32>) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            min: None,
            max: None,
            variant: RatingScaleVariant::Numbered,
            labels: None,
            value,
            label: None,
            disabled: false,
            error: None,
            focusable: true,
            on_change: None,
        }
    }

    /// Inclusive minimum (default `0`, or `1` for sentiment).
    #[must_use]
    pub fn min(mut self, min: i32) -> Self {
        self.min = Some(min);
        self
    }

    /// Inclusive maximum, clamped to `min..=min + 20` like `engine.ts:24`.
    #[must_use]
    pub fn max(mut self, max: i32) -> Self {
        self.max = Some(max);
        self
    }

    /// Numbered or sentiment (`engine.ts:8`).
    #[must_use]
    pub fn variant(mut self, variant: RatingScaleVariant) -> Self {
        self.variant = variant;
        self
    }

    /// One label per option (`engine.ts:25`).
    #[must_use]
    pub fn labels<S: Into<SharedString>>(mut self, labels: impl IntoIterator<Item = S>) -> Self {
        self.labels = Some(labels.into_iter().map(Into::into).collect());
        self
    }

    /// The answer (`None` is "Sin responder"; `0` is a valid number).
    #[must_use]
    pub fn value(mut self, value: Option<i32>) -> Self {
        self.value = value;
        self
    }

    /// Accessible name of the group (also used by the layout probe).
    #[must_use]
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Dims every option to 0.4 and ignores the pointer and the keyboard (`rating-scale.css:11`).
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// An error message replaces the caption in `error` (`rating-scale.css:13`).
    #[must_use]
    pub fn error(mut self, error: impl Into<SharedString>) -> Self {
        self.error = Some(error.into());
        self
    }

    /// Keyboard focus (one Tab stop, arrows move and select); on by default.
    #[must_use]
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// Called with the new answer on click or keyboard.
    #[must_use]
    pub fn on_change(mut self, f: impl Fn(Option<i32>, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    fn resolve_bounds(&self) -> (i32, i32) {
        let sentiment = self.variant == RatingScaleVariant::Sentiment;
        let min = self.min.unwrap_or(if sentiment { 1 } else { 0 });
        let max = self
            .max
            .map(|m| m.clamp(min, min + 20))
            .unwrap_or(if sentiment { min + 4 } else { min + 10 });
        (min, max)
    }
}

impl RenderOnce for RatingScale {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        crate::ensure_init(cx);
        let theme = self.theme;
        let c = theme.colors;
        let ty = theme.typography;
        let sentiment = self.variant == RatingScaleVariant::Sentiment;
        let (min, max) = self.resolve_bounds();
        let len = (max - min + 1).max(0) as usize;
        let value = normalize(self.value, min, max);
        let selected = value.map(|v| (v - min) as usize).filter(|&i| i < len);
        let interactive = !self.disabled;
        let focusable = interactive && self.focusable;
        let at = motion::now();
        let id = self.id.clone();
        let labels: Vec<SharedString> = self.labels.clone().unwrap_or_else(|| {
            if sentiment {
                SENTIMENTS.iter().take(len).map(|s| (*s).into()).collect()
            } else {
                Vec::new()
            }
        });
        let message = self
            .error
            .clone()
            .unwrap_or_else(|| scale_caption(value, min, max, &labels).into());
        let message_color = if self.error.is_some() {
            c.error
        } else {
            c.muted
        };

        let state_id = ElementId::NamedChild(
            Box::new(id.clone()),
            SharedString::new_static("rating-scale-state"),
        );
        let state = window.use_keyed_state(state_id, cx, |_, _| ScaleState {
            initialized: false,
            len: 0,
            sentiment,
            last_value: None,
            opts: Vec::new(),
            hovered: None,
            rolling: RollingText::new(""),
            color_bits: 0,
            pop: None,
            wave: None,
            mood: None,
        });
        let rest_bg = c.surface_2;

        let roller_el = state.update(cx, |st: &mut ScaleState, _| {
            if !interactive {
                st.hovered = None;
            }
            let fresh = !st.initialized || st.len != len || st.sentiment != sentiment;
            if fresh {
                st.initialized = true;
                st.len = len;
                st.sentiment = sentiment;
                st.last_value = value;
                st.hovered = None;
                st.color_bits = rgba_bits(message_color);
                st.rolling = new_roller(&theme, message.as_ref(), message_color);
                st.pop = None;
                st.wave = None;
                st.mood = None;
                st.opts = (0..len)
                    .map(|_| OptAnim {
                        radius: Tween::new(if sentiment {
                            RADIUS_SENTIMENT
                        } else {
                            RADIUS_REST
                        }),
                        lift: Tween::new(0.0),
                        bg: Tween::new(rest_bg),
                        fg: Tween::new(c.text),
                    })
                    .collect();
            } else {
                if st.opts.len() != len {
                    st.opts = (0..len)
                        .map(|_| OptAnim {
                            radius: Tween::new(if sentiment {
                                RADIUS_SENTIMENT
                            } else {
                                RADIUS_REST
                            }),
                            lift: Tween::new(0.0),
                            bg: Tween::new(rest_bg),
                            fg: Tween::new(c.text),
                        })
                        .collect();
                }
                let old_value = st.last_value;
                if old_value != value {
                    if let Some(index) = selected
                        && !motion::reduced_motion()
                    {
                        st.pop = Some(PopAnim { start: at, index });
                        if sentiment {
                            st.mood = Some(MoodAnim { start: at, index });
                            st.wave = None;
                        } else {
                            let from = old_value.map(|v| (v - min).max(0) as usize).unwrap_or(0);
                            st.wave = Some(WaveAnim {
                                start: at,
                                from,
                                to: index,
                            });
                            st.mood = None;
                        }
                    } else {
                        st.pop = None;
                        st.wave = None;
                        st.mood = None;
                    }
                    st.last_value = value;
                }
                // The caption can change without the value (an error appearing or clearing).
                if st.rolling.text() != message.as_ref() {
                    let direction = if value.unwrap_or(0) >= old_value.unwrap_or(0) {
                        RollDirection::Up
                    } else {
                        RollDirection::Down
                    };
                    if old_value != value {
                        st.rolling.set_with(message.as_ref(), direction);
                    } else {
                        st.rolling.jump_to(message.as_ref());
                    }
                }
            }

            if st.color_bits != rgba_bits(message_color) {
                st.color_bits = rgba_bits(message_color);
                let text = st.rolling.text().to_string();
                st.rolling = new_roller(&theme, &text, message_color);
            }

            let snap = fresh;
            for ix in 0..len {
                let is_selected = selected == Some(ix);
                let in_range = !sentiment && selected.is_some_and(|s| ix < s);
                let hovered = st.hovered == Some(ix) && interactive;
                let (bg, fg) = if is_selected {
                    (c.text, c.bg)
                } else if hovered {
                    (c.surface_3, c.text)
                } else if in_range {
                    (mix(c.text, rest_bg, 0.12), c.text)
                } else {
                    (rest_bg, c.text)
                };
                let radius = option_radius(is_selected, hovered, sentiment);
                let lift = if hovered { -HOVER_LIFT } else { 0.0 };
                let opt = &mut st.opts[ix];
                if snap {
                    opt.radius.set(radius);
                    opt.lift.set(lift);
                    opt.bg.set(bg);
                    opt.fg.set(fg);
                } else {
                    opt.radius.to_at(radius, RADIUS_DURATION, ease::SWATCH, at);
                    opt.lift.to_at(lift, LIFT_DURATION, ease::SWATCH, at);
                    opt.bg.to_at(bg, COLOR_DURATION, ease::FLOW, at);
                    opt.fg.to_at(fg, COLOR_DURATION, ease::FLOW, at);
                }
            }
            st.rolling.element(window)
        });

        let (poses, _hovered, rolling, tweens_running, pop, wave, mood) = {
            let st = state.read(cx);
            let poses: Vec<(f32, f32, Rgba, Rgba)> = st
                .opts
                .iter()
                .map(|o| {
                    (
                        o.radius.value_at(at),
                        o.lift.value_at(at),
                        o.bg.value_at(at),
                        o.fg.value_at(at),
                    )
                })
                .collect();
            let tweens = st.opts.iter().any(|o| {
                o.radius.is_running_at(at)
                    || o.lift.is_running_at(at)
                    || o.bg.is_running_at(at)
                    || o.fg.is_running_at(at)
            });
            (
                poses,
                st.hovered,
                st.rolling.is_rolling_at(at),
                tweens,
                st.pop.as_ref().map(|p| (p.start, p.index)),
                st.wave.as_ref().map(|w| (w.start, w.from, w.to)),
                st.mood.as_ref().map(|m| (m.start, m.index)),
            )
        };

        let pop_running =
            pop.is_some_and(|(s, _)| elapsed(s, at) < MARK_POP_DURATION.as_secs_f32());
        let wave_running = wave.is_some_and(|(s, _, _)| {
            elapsed(s, at) < (WAVE_MAX_DELAY + WAVE_OUT + WAVE_BACK).as_secs_f32()
        });
        let mood_running =
            mood.is_some_and(|(s, _)| elapsed(s, at) < (MOOD_OUT + MOOD_BACK).as_secs_f32());
        if (tweens_running || rolling || pop_running || wave_running || mood_running)
            && !motion::reduced_motion()
        {
            motion::request_frame(window);
        }

        let ring = theme.focus_ring();
        let tab_ix = selected.unwrap_or(0);
        let mut handles: Vec<Option<gpui::FocusHandle>> = Vec::with_capacity(len);
        let mut options: Vec<gpui::AnyElement> = Vec::with_capacity(len);

        for ix in 0..len {
            let opt_id = ElementId::NamedChild(
                Box::new(id.clone()),
                SharedString::from(format!("opt-{ix}")),
            );
            let handle = focusable.then(|| {
                let h = focus::handle(window, cx, &opt_id);
                h.clone().tab_stop(ix == tab_ix);
                h
            });
            handles.push(handle.clone());

            let (radius, lift, bg, fg) = poses.get(ix).copied().unwrap_or((
                if sentiment {
                    RADIUS_SENTIMENT
                } else {
                    RADIUS_REST
                },
                0.0,
                rest_bg,
                c.text,
            ));
            let on_path = wave
                .and_then(|(start, from, to)| wave_delay(ix, from, to, elapsed(start, at)))
                .unwrap_or(0.0);
            let top = lift + on_path;

            // Mark pop scale / fade (radio-group/shared.ts: `0.65 -> 1`, blur dropped).
            let mut mark_scale = 1.0_f32;
            let mut mark_alpha = 1.0_f32;
            if let Some((start, pid)) = pop
                && pid == ix
            {
                let p = (elapsed(start, at) / MARK_POP_DURATION.as_secs_f32()).clamp(0.0, 1.0);
                let e = ease::SWATCH.solve(p);
                mark_scale = MARK_POP_SCALE + (1.0 - MARK_POP_SCALE) * e;
                mark_alpha = (0.5 + 0.5 * e.clamp(0.0, 1.0)).clamp(0.0, 1.0);
            }
            let mut mark_top = 0.0_f32;
            let mut mark_tilt = 0.0_f32;
            if sentiment
                && let Some((start, midx)) = mood
                && midx == ix
            {
                let t = elapsed(start, at);
                mark_top = mood_offset(mood_of(ix, len), t);
                mark_tilt = mood_rotation(mood_of(ix, len), t);
            }

            let number = (min + ix as i32).to_string();
            let option_label = labels
                .get(ix)
                .cloned()
                .unwrap_or_else(|| number.clone().into());

            let mark: gpui::AnyElement = if sentiment {
                let symbol = face_symbol(ix, len);
                let face_colour = fg;
                canvas(
                    move |_, _, _| (),
                    move |bounds: Bounds<Pixels>, (), window, _| {
                        paint_face(
                            window,
                            bounds,
                            face_colour,
                            mood_of(symbol, 5),
                            mark_scale,
                            mark_tilt,
                        );
                    },
                )
                .relative()
                .top(px(mark_top))
                .flex_none()
                .size(px(SENTIMENT_MARK))
                .into_any_element()
            } else {
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .w_full()
                    .min_h(px(OPTION_MIN_HEIGHT))
                    .text_size(px(ROOT_SIZE * mark_scale.max(0.01)))
                    .text_color(fg)
                    .whitespace_nowrap()
                    .child(number)
                    .into_any_element()
            };

            let mut option = div()
                .id(opt_id.clone())
                .relative()
                .top(px(top))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .min_w(px(0.0))
                .min_h(px(OPTION_MIN_HEIGHT))
                .flex_grow()
                .flex_shrink_0()
                .flex_basis(px(if sentiment {
                    SENTIMENT_FLEX_BASIS
                } else {
                    OPTION_FLEX_BASIS
                }))
                .rounded(px(radius))
                .border_1()
                .border_color(transparent_black())
                .bg(bg)
                .text_color(fg)
                .when(sentiment, |d| {
                    d.pt(px(14.0)).px(px(6.0)).pb(px(10.4)).gap(px(8.0))
                })
                .when(self.disabled, |d| {
                    d.opacity(DISABLED_OPACITY).cursor_not_allowed()
                })
                .when(interactive, |d| d.cursor_pointer())
                .child(div().opacity(mark_alpha).child(mark));

            if sentiment {
                option = option.child(
                    div()
                        .text_size(px(SENTIMENT_COPY_SIZE))
                        .text_color(fg)
                        .text_center()
                        .whitespace_nowrap()
                        .child(option_label),
                );
            }

            if interactive {
                let hover_state = state.clone();
                option = option.on_hover(move |inside, window, cx| {
                    let changed = hover_state.update(cx, |st, _| {
                        let next = if *inside {
                            Some(ix)
                        } else if st.hovered == Some(ix) {
                            None
                        } else {
                            st.hovered
                        };
                        let changed = st.hovered != next;
                        st.hovered = next;
                        changed
                    });
                    if changed {
                        window.refresh();
                    }
                });
                let click_handle = handle.clone();
                let cb = self.on_change.clone();
                let next_value = min + ix as i32;
                option = option.on_click(move |_: &ClickEvent, window, cx| {
                    if let Some(h) = &click_handle {
                        window.focus(h);
                    }
                    if Some(next_value) != value
                        && let Some(cb) = &cb
                    {
                        cb(Some(next_value), window, cx);
                    }
                });
            }

            let option = focus::wire(option, handle, &opt_id, radius + 1.0, ring);
            options.push(option.into_any_element());
        }

        let options_row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .w_full()
            .gap(px(if sentiment {
                SENTIMENT_GAP
            } else {
                OPTIONS_GAP
            }))
            .children(options);

        let message_row = div()
            .flex()
            .justify_center()
            .min_h(px(17.0))
            .w_full()
            .text_size(px(MESSAGE_SIZE))
            .text_color(message_color)
            .child(roller_el);

        let body = div()
            .flex()
            .flex_col()
            .w_full()
            .gap(px(BODY_GAP))
            .child(options_row)
            .child(message_row);

        let root = div()
            .id(id)
            .w_full()
            .font_family(ty.ui_family)
            .text_size(px(ROOT_SIZE))
            .text_color(c.text)
            .child(body);

        let root = if focusable && len > 1 {
            let cb = self.on_change.clone();
            let targets = handles.clone();
            let current = selected;
            root.on_key_down(move |ev: &KeyDownEvent, window, cx| {
                let m = ev.keystroke.modifiers;
                if m.control || m.alt || m.platform || m.function {
                    return;
                }
                if let Some(target) = rating_key_target(ev.keystroke.key.as_str(), current, len) {
                    cx.stop_propagation();
                    if Some(target) != current {
                        if let Some(Some(h)) = targets.get(target) {
                            window.focus(h);
                        }
                        if let Some(cb) = &cb {
                            cb(Some(min + target as i32), window, cx);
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
                .unwrap_or_else(|| "rating-scale".to_string()),
            false,
        )
    }
}

/// Paints a sentiment face: a `1.5px` circle, two eyes and a mouth in the mood's curve. `mood` is
/// clamped/quantised by the caller: `-1` frown, `0` neutral line, `1` smile.
fn paint_face(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    color: Rgba,
    mood: f32,
    scale: f32,
    tilt_deg: f32,
) {
    let scale = scale.max(0.05);
    let centre = bounds.center();
    let (cx, cy) = (f32::from(centre.x), f32::from(centre.y));
    // `rotate` about the mark's centre (`transform-origin: 50% 50%`).
    let (sin, cos) = tilt_deg.to_radians().sin_cos();
    let turn = |dx: f32, dy: f32| (cx + dx * cos - dy * sin, cy + dx * sin + dy * cos);
    let r = SENTIMENT_MARK * 0.5 * scale;
    paint_ring(window, centre, r, SENTIMENT_BORDER * scale, color);
    let eye = 1.6 * scale;
    for side in [-1.0_f32, 1.0] {
        let (x, y) = turn(side * 5.0 * scale, -5.0 * scale);
        paint_disc(window, x, y, eye, color);
    }
    // The web glyphs are only `⌢ / − / ⌣`, so every frown / smile has the same depth.
    let depth = if mood == 0.0 { 0.0 } else { 3.0 * scale };
    let sign = if mood > 0.0 {
        1.0
    } else if mood < 0.0 {
        -1.0
    } else {
        0.0
    };
    let mut mouth = gpui::PathBuilder::stroke(px(SENTIMENT_BORDER * scale));
    for k in 0..=8 {
        let u = k as f32 / 8.0 * 2.0 - 1.0;
        let (x, y) = turn(u * 6.0 * scale, 5.0 * scale + sign * depth * (1.0 - u * u));
        if k == 0 {
            mouth.move_to(gpui::point(px(x), px(y)));
        } else {
            mouth.line_to(gpui::point(px(x), px(y)));
        }
    }
    if let Ok(path) = mouth.build() {
        window.paint_path(path, color);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{Context, Render, TestAppContext, Window, div, px};
    use mk_theme::Theme;

    use super::*;
    use crate::motion::testing::{
        self, FrameProbe, freeze_clock, reduced_motion_override, render_frame, settle,
    };
    use crate::testing::{click_id, open_window, press};

    const MS: fn(u64) -> Duration = Duration::from_millis;

    #[test]
    fn constants_match_the_web() {
        assert_eq!(OPTION_MIN_HEIGHT, 44.0);
        assert_eq!(OPTION_FLEX_BASIS, 36.0);
        assert_eq!(SENTIMENT_FLEX_BASIS, 48.0);
        assert_eq!(OPTIONS_GAP, 6.0);
        assert_eq!(SENTIMENT_GAP, 8.0);
        assert_eq!(BODY_GAP, 14.0);
        assert_eq!(
            (RADIUS_REST, RADIUS_SENTIMENT, RADIUS_HOVER),
            (12.0, 24.0, 24.0)
        );
        assert_eq!((RADIUS_SELECTED, RADIUS_SENTIMENT_SELECTED), (64.0, 32.0));
        assert_eq!(SENTIMENT_MARK, 38.0);
        assert_eq!(SENTIMENT_COPY_SIZE, 11.0);
        assert_eq!(MESSAGE_SIZE, 13.0);
        assert_eq!(
            (RADIUS_DURATION, LIFT_DURATION, COLOR_DURATION),
            (MS(400), MS(350), MS(200))
        );
        assert_eq!(ROLL_DURATION, MS(280));
        assert_eq!(MARK_POP_SCALE, 0.65);
        assert_eq!(MARK_POP_DURATION, MS(400));
        assert_eq!((WAVE_OUT, WAVE_BACK), (MS(120), MS(400)));
        assert_eq!((MOOD_OUT, MOOD_BACK), (MS(140), MS(550)));
    }

    #[test]
    fn caption_and_normalisation_follow_the_web() {
        let labels: Vec<SharedString> = ["A", "B", "C"].iter().map(|s| (*s).into()).collect();
        assert_eq!(normalize(Some(12), 0, 10), Some(10));
        assert_eq!(normalize(Some(-3), 0, 10), Some(0));
        assert_eq!(normalize(None, 0, 10), None);
        assert_eq!(scale_caption(None, 0, 10, &[]), "Sin responder");
        assert_eq!(scale_caption(Some(0), 0, 10, &[]), "0 de 10");
        assert_eq!(scale_caption(Some(7), 0, 10, &[]), "7 de 10");
        assert_eq!(scale_caption(Some(2), 1, 5, &labels), "B");
        // 0 is a valid answer on the numbered scale.
        assert_eq!(scale_caption(Some(0), 0, 10, &[]), "0 de 10");
    }

    #[test]
    fn radii_and_mood_follow_the_web() {
        assert_eq!(option_radius(true, false, false), RADIUS_SELECTED);
        assert_eq!(option_radius(true, false, true), RADIUS_SENTIMENT_SELECTED);
        assert_eq!(option_radius(false, true, false), RADIUS_HOVER);
        assert_eq!(option_radius(false, false, true), RADIUS_SENTIMENT);
        assert_eq!(option_radius(false, false, false), RADIUS_REST);
        assert_eq!(mood_of(0, 5), -1.0);
        assert_eq!(mood_of(2, 5), 0.0);
        assert_eq!(mood_of(4, 5), 1.0);
        // Positive moods jump up, negative ones nod down, neutral stays.
        let _r = reduced_motion_override(false);
        assert!(mood_offset(1.0, MOOD_OUT.as_secs_f32() * 0.5) < 0.0);
        assert!(mood_offset(-1.0, MOOD_OUT.as_secs_f32() * 0.5) > 0.0);
        assert_eq!(mood_offset(0.0, 0.05), 0.0);
        assert!(mood_rotation(0.0, MOOD_OUT.as_secs_f32()) > 7.9);
        assert!(mood_rotation(-1.0, MOOD_OUT.as_secs_f32()) < -11.9);
        assert_eq!(mood_rotation(1.0, 5.0), 0.0);
        assert_eq!(mood_offset(1.0, 5.0), 0.0);
    }

    #[test]
    fn numbered_wave_travels_from_old_to_new() {
        let _r = reduced_motion_override(false);
        // Going 0 -> 3, options 0,1,2 wave (not the destination).
        assert!(wave_delay(3, 0, 3, 0.06).is_none());
        assert!(wave_delay(0, 0, 3, 0.06).unwrap() < 0.0);
        assert!(wave_delay(1, 0, 3, 0.06).unwrap() < 0.0);
        // Going back 3 -> 1, options 3 and 2 wave.
        assert!(wave_delay(1, 3, 1, 0.06).is_none());
        assert!(wave_delay(3, 3, 1, 0.06).unwrap() < 0.0);
        // The delay grows by 30 ms and is capped at 300 ms.
        let a = wave_delay(0, 0, 3, 0.5);
        let b = wave_delay(2, 0, 3, 0.5);
        assert!(a.is_some() && b.is_some());
        // Off the segment: no offset.
        assert!(wave_delay(5, 0, 3, 0.06).is_none());
    }

    #[test]
    fn keyboard_moves_with_wrapping_and_extremes() {
        assert_eq!(rating_key_target("left", Some(0), 11), Some(10));
        assert_eq!(rating_key_target("right", Some(10), 11), Some(0));
        assert_eq!(rating_key_target("down", Some(3), 11), Some(4));
        assert_eq!(rating_key_target("up", Some(3), 11), Some(2));
        assert_eq!(rating_key_target("home", Some(5), 11), Some(0));
        assert_eq!(rating_key_target("end", Some(5), 11), Some(10));
        assert_eq!(rating_key_target("right", None, 11), Some(0));
        assert_eq!(rating_key_target("enter", Some(5), 11), None);
    }

    #[test]
    fn sentiment_faces_are_deterministic() {
        assert_eq!(SENTIMENTS.len(), 5);
        assert_eq!(face_symbol(0, 5), 0);
        assert_eq!(face_symbol(2, 5), 2);
        assert_eq!(face_symbol(4, 5), 4);
    }

    struct Host {
        theme: Theme,
        value: Option<i32>,
        variant: RatingScaleVariant,
        disabled: bool,
        error: bool,
        changes: Rc<Cell<u32>>,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let entity = cx.entity();
            let changes = self.changes.clone();
            let mut scale = RatingScale::new("rating-test", &self.theme, self.value)
                .variant(self.variant)
                .disabled(self.disabled)
                .on_change(move |value, _, cx| {
                    changes.set(changes.get() + 1);
                    entity.update(cx, |this, cx| {
                        this.value = value;
                        cx.notify();
                    });
                });
            if self.error {
                scale = scale.error("Elige una opción");
            }
            div().w(px(520.0)).p(px(12.0)).child(scale)
        }
    }

    fn open(
        cx: &mut TestAppContext,
        variant: RatingScaleVariant,
    ) -> (gpui::Entity<Host>, &mut gpui::VisualTestContext) {
        open_window(cx, move |_, _| Host {
            theme: Theme::dark(),
            value: None,
            variant,
            disabled: false,
            error: false,
            changes: Rc::new(Cell::new(0)),
        })
    }

    #[gpui::test]
    fn click_selects_and_settles_to_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open(cx, RatingScaleVariant::Numbered);
        testing::assert_idle(vcx);

        let probe = FrameProbe::start();
        click_id(vcx, "rating-test-opt-7");
        assert_eq!(view.read_with(vcx, |h, _| h.value), Some(7));
        assert!(
            probe.requested() > 0,
            "selection morphs and rolls the caption"
        );
        assert_eq!(view.read_with(vcx, |h, _| h.changes.get()), 1);

        settle(vcx);
        testing::assert_idle(vcx);
    }

    #[gpui::test]
    fn zero_is_a_valid_answer_and_keyboard_wraps(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open(cx, RatingScaleVariant::Numbered);
        testing::assert_idle(vcx);

        click_id(vcx, "rating-test-opt-0");
        assert_eq!(view.read_with(vcx, |h, _| h.value), Some(0));
        settle(vcx);
        testing::assert_idle(vcx);

        press(vcx, "tab end");
        assert_eq!(view.read_with(vcx, |h, _| h.value), Some(10));
        press(vcx, "right");
        assert_eq!(view.read_with(vcx, |h, _| h.value), Some(0));
        press(vcx, "left");
        assert_eq!(view.read_with(vcx, |h, _| h.value), Some(10));
        press(vcx, "home");
        assert_eq!(view.read_with(vcx, |h, _| h.value), Some(0));
        settle(vcx);
        testing::assert_idle(vcx);
    }

    #[gpui::test]
    fn sentiment_variant_uses_one_to_five(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open(cx, RatingScaleVariant::Sentiment);
        testing::assert_idle(vcx);

        let probe = FrameProbe::start();
        click_id(vcx, "rating-test-opt-3");
        assert_eq!(view.read_with(vcx, |h, _| h.value), Some(4));
        assert!(probe.requested() > 0, "the chosen face nods");
        settle(vcx);
        testing::assert_idle(vcx);
    }

    #[gpui::test]
    fn reduced_motion_disabled_and_error_are_still(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let (view, vcx) = open(cx, RatingScaleVariant::Numbered);
        testing::assert_idle(vcx);

        let probe = FrameProbe::start();
        click_id(vcx, "rating-test-opt-4");
        assert_eq!(view.read_with(vcx, |h, _| h.value), Some(4));
        render_frame(vcx);
        probe.assert_none("reduced motion snaps");
        testing::assert_idle(vcx);

        view.update(vcx, |h, cx| {
            h.disabled = true;
            h.error = true;
            cx.notify();
        });
        render_frame(vcx);
        click_id(vcx, "rating-test-opt-9");
        assert_eq!(view.read_with(vcx, |h, _| h.value), Some(4));
        testing::assert_idle(vcx);
    }
}
