//! `WaveformPlayer`: a controlled waveform player (no audio engine) built as a row of rounded bars
//! with a cut-out head, the web `components/waveform-player`
//! (`waveform-player.css`, `engine.ts`, `react.tsx`).
//!
//! The kit does not decode or play audio. The caller owns the state the web engine derives from an
//! `HTMLAudioElement` and passes it in (`.position`, `.duration`, `.playing` / `.status`, `.rate`)
//! and receives `on_toggle`, `on_seek` and `on_rate`; it re-renders the control from them. Peaks are
//! supplied by the app (0…1, never analysed here).
//!
//! - **Geometry** (`waveform-player.css:13-20`): a 56 px circle play/pause button
//!   (`background: text`, ink `bg`) next to a body; the body holds a 64 px `surface-2` track
//!   (radius 24) and a footer with the time and the optional rate pill.
//! - **Wave** (`:21-23`): 12…72 pill bars (radius 64), 3 px apart, inset 14 px horizontally and
//!   12 px vertically; a bar is `8 + peak * 92` % of the wave height. Bars left of the head use
//!   `text`, the rest `outline-soft`. Bars that cross the head bounce `scaleY .72 -> 1` in 0.35 s
//!   `SWATCH` (`engine.ts:120-124`), approximated as a height change.
//! - **Head** (`:24-26`): a 4 px `text` bar framed by a 3 px `wave-surface` border, 44/50/54 px of
//!   content at rest / hover / held, eased 0.35 s `SWATCH`; scrolls with the progress.
//!   The hover/held height growth stands in for the web `press()` (GPUI has no transforms).
//! - **Toggle** (`:14-18`): 56 px circle, radius 28 -> 22 on hover -> 20 while playing, eased
//!   0.4 s `PLAYFUL`; the play/pause glyph swaps with a 0.3 s `POP` scale-and-fade (blur omitted).
//! - **Rate** (`:35-37`): a 44x36 pill whose inline padding opens 12 -> 16 px (0.35 s `SWATCH`),
//!   its digits rolling (`rollDigits`, 0.28 s); hidden when fewer than two rates are supplied.
//! - **Seek**: a click or drag anywhere on the track maps inside the 14 px rails
//!   (`engine.ts:279-291`); arrows move 0.1 s, Page keys a tenth of the duration, Home/End the ends.
//!   A preview pill shows the time under the pointer (or the focused position), pinned inside
//!   `.04…96` (`engine.ts:127-129`).
//! - **States**: disabled fades the toggle/rate `.5` and the track `.55` (`:41-43`); loading,
//!   ended and error show a message under the body (error in `--mk-error`, `:44`).
//!
//! # Differences from the web
//!
//! GPUI cannot scale or blur arbitrary elements: the play/pause swap keeps opacity and size, the
//! bar bounce is a height change, the head's press is the held height, and the preview's
//! `backdrop-filter: blur(16px)` becomes the glass-inverse fill (the same deviation
//! `slider.rs` documents). Audio decoding, `play()`/`pause()`, and the native `aria` tree are the
//! app's job (the web engine owns an `HTMLAudioElement`; this kit has none).
//!
//! ```ignore
//! WaveformPlayer::new("voice", &theme)
//!     .peaks(peaks)              // 0..1, up to 256
//!     .position(3.0)
//!     .duration(6.0)
//!     .playing(playing)
//!     .rate(rate)
//!     .on_toggle(|_, cx| { /* app.play() / app.pause() */ })
//!     .on_seek(|secs, _, cx| { /* app.seek(secs) */ })
//!     .on_rate(|rate, _, cx| { /* app.set_rate(rate) */ })
//! ```

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, BorderStyle, Bounds, ClickEvent, ElementId, FontWeight, Hsla, IntoElement, MouseButton,
    PathBuilder, Pixels, RenderOnce, Rgba, SharedString, Styled, Window, canvas, div, point,
    prelude::*, px, quad, relative, size, transparent_black,
};
use mk_theme::palette::GLASS_INVERSE_ALPHA;
use mk_theme::{Theme, rgb};

use crate::bar_slider::bar_scale_at;
use crate::focus::{self, FocusNext, FocusPrev};
use crate::motion::{self, RollingText, Tween, ease};
use crate::slider::{
    SLIDER_CONTEXT, SliderDecrease, SliderIncrease, SliderMax, SliderMin, SliderPageDown,
    SliderPageUp,
};

pub(crate) type ToggleFn = dyn Fn(&mut Window, &mut App) + 'static;
pub(crate) type SeekFn = dyn Fn(f32, &mut Window, &mut App) + 'static;
pub(crate) type RateFn = dyn Fn(f32, &mut Window, &mut App) + 'static;

/// Track height (`[data-mk-wave-track] { height: 4rem }`, `waveform-player.css:20`).
pub const TRACK_HEIGHT: f32 = 64.0;
/// Track corner radius (`border-radius: 24px`, `:20`).
pub const TRACK_RADIUS: f32 = 24.0;
/// Wave horizontal inset (`inset: 12px var(--mk-wave-inset)`, `--mk-wave-inset: 14px`, `:6,21`).
pub const WAVE_INSET: f32 = 14.0;
/// Wave vertical inset (`inset: 12px …`, `:21`).
pub const WAVE_TOP: f32 = 12.0;
/// Gap between bars (`gap: 3px`, `:21`).
pub const BAR_GAP: f32 = 3.0;
/// Minimum bar height (`min-height: 4px`, `:22`).
pub const BAR_MIN_HEIGHT: f32 = 4.0;
/// Bar corner radius (`border-radius: 64px`, `:22`).
pub const BAR_RADIUS: f32 = 64.0;
/// Bar height at the smallest peak (`height: 8 + peak * 92 %`, `engine.ts:247`).
pub const BAR_LOW: f32 = 0.08;
/// Bar height span over peaks (`92 %`, `engine.ts:247`).
pub const BAR_SPAN: f32 = 0.92;
/// Neutral bar height when the app supplies no peaks (`Array(48).fill(0.24)`, `engine.ts:235`).
pub const NEUTRAL_PEAK: f32 = 0.24;
/// Neutral bar count (`48`, `engine.ts:235`).
pub const NEUTRAL_BARS: usize = 48;
/// Most peaks the component reads (`slice(0, 256)`, `engine.ts:235`).
pub const MAX_PEAKS: usize = 256;
/// Fewest / most bars drawn (`Math.max(12, Math.min(72, …))`, `engine.ts:240`).
pub const MIN_BARS: usize = 12;
pub const MAX_BARS: usize = 72;
/// Default bar count when the caller does not choose one (≈ the demo width).
pub const DEFAULT_BARS: usize = 48;
/// Head content width (`width: 4px`, `:24`).
pub const HEAD_WIDTH: f32 = 4.0;
/// Head radius (`border-radius: 64px`, `:24`).
pub const HEAD_RADIUS: f32 = 64.0;
/// Head border (`border: 3px solid …`, `:24`).
pub const HEAD_BORDER: f32 = 3.0;
/// Head border while held (`border-width: 5px`, `:25`).
pub const HEAD_SCRUB_BORDER: f32 = 5.0;
/// Total head heights (content `calc(100% - 20px)` + borders, `:24-25`).
pub const HEAD_REST_HEIGHT: f32 = 50.0;
pub const HEAD_HOVER_HEIGHT: f32 = 56.0;
pub const HEAD_SCRUB_HEIGHT: f32 = 64.0;
/// Head growth (`transition: height .35s var(--mk-ease-swatch)`, `:24`).
pub const HEAD_TRANSITION: Duration = Duration::from_millis(350);
/// Play/pause button (`width/height: 3.5rem`, `:14`).
pub const TOGGLE_SIZE: f32 = 56.0;
pub const TOGGLE_RADIUS: f32 = 28.0;
/// Radius on hover (`border-radius: 22px`, `:15`) and while playing (`20px`, `:17`).
pub const TOGGLE_HOVER_RADIUS: f32 = 22.0;
pub const TOGGLE_PLAYING_RADIUS: f32 = 20.0;
/// Radius morph (`transition: border-radius .4s var(--mk-ease-playful)`, `:14`).
pub const TOGGLE_RADIUS_DURATION: Duration = Duration::from_millis(400);
/// Glyph box (`width/height: 24px`, `:16`) and size (`1.4rem`, `:18`).
pub const TOGGLE_ICON_BOX: f32 = 24.0;
pub const TOGGLE_ICON_SIZE: f32 = 22.4;
/// Glyph swap (`duration: .3, ease: EASE.pop`, `engine.ts:141`).
pub const ICON_SWAP_DURATION: Duration = Duration::from_millis(300);
/// Disabled toggle / rate (`opacity: .5`, `:41`).
pub const CONTROL_DISABLED_OPACITY: f32 = 0.5;
/// Disabled track (`opacity: .55`, `:42`).
pub const TRACK_DISABLED_OPACITY: f32 = 0.55;
/// Rate pill (`min-width: 44px; min-height: 36px`, `:35`).
pub const RATE_MIN_WIDTH: f32 = 44.0;
pub const RATE_MIN_HEIGHT: f32 = 36.0;
/// Rate radius (`border-radius: 64px`, `:35`).
pub const RATE_RADIUS: f32 = 64.0;
/// Rate inline padding (`padding: .375rem .75rem`, `:35`) and its hover growth (`1rem`, `:36`).
pub const RATE_PAD: f32 = 12.0;
pub const RATE_PAD_HOVER: f32 = 16.0;
pub const RATE_PAD_DURATION: Duration = Duration::from_millis(350);
/// Rate digit roll (`rollDigits(rate, label, 1, .28)`, `engine.ts:156`).
pub const RATE_ROLL_DURATION: Duration = Duration::from_millis(280);
/// Rate digit size (`font: 600 .75rem var(--mk-font)`, `waveform-player.css:35`).
pub const RATE_FONT_SIZE: f32 = 12.0;
/// Body column gap (`gap: .5rem`, `:19`).
pub const BODY_GAP: f32 = 8.0;
/// Content grid column gap (`column-gap: .875rem`, `:13`).
pub const CONTENT_GAP: f32 = 14.0;
/// Footer (`min-height: 2rem; gap: .75rem`, `:33`).
pub const FOOTER_MIN_HEIGHT: f32 = 32.0;
pub const FOOTER_GAP: f32 = 12.0;
/// Time text (`font-size: .75rem`, `:34`).
pub const TIME_FONT_SIZE: f32 = 12.0;
/// The web range step (`range.step = '0.1'`, `engine.ts:91`).
pub const SEEK_STEP: f32 = 0.1;
/// The preview stays inside `left: .04…96` (`engine.ts:128`).
pub const PREVIEW_EDGE: f32 = 0.04;
/// Preview gap above the track (`bottom: calc(100% + 10px)`, `:27`).
pub const PREVIEW_GAP: f32 = 10.0;
/// Preview padding (`padding: .4rem .7rem`, `waveform-player.css:27`).
pub const PREVIEW_PADDING_X: f32 = 11.2;
pub const PREVIEW_PADDING_Y: f32 = 6.4;
/// Preview text (`font-size: .6875rem`, `:27`).
pub const PREVIEW_FONT_SIZE: f32 = 11.0;
/// Message text (`font-size: .75rem; line-height: 1.5`, `:38`).
pub const MESSAGE_FONT_SIZE: f32 = 12.0;
pub const MESSAGE_LINE_HEIGHT: f32 = 18.0;

const MESSAGE_LOADING: &str = "Cargando audio…";
const MESSAGE_ENDED: &str = "Audio finalizado";
const MESSAGE_ERROR: &str = "No se pudo cargar el audio. Comprueba el archivo.";

/// The player's status, mirroring the web engine's `WaveformPlayerStatus` (`engine.ts:7`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WaveformStatus {
    /// No audio loaded.
    #[default]
    Idle,
    /// Metadata coming in; a play request is pending.
    Loading,
    /// Duration known, not playing.
    Ready,
    /// Playing.
    Playing,
    /// Paused with a position.
    Paused,
    /// Reached the end.
    Ended,
    /// A load or play failed.
    Error,
}

/// Formats `seconds` like the web `clock` (`engine.ts:46`): `m:ss`, rounding down and padding the
/// seconds to two digits. Negative or non-finite values read `0:00`. Pure, so it is unit tested.
pub fn format_time(seconds: f32) -> String {
    let total = if seconds.is_finite() && seconds > 0.0 {
        seconds.floor() as i64
    } else {
        0
    };
    format!("{}:{:02}", total / 60, total % 60)
}

/// Formats a playback rate like the web `` `${rate}×` `` (`engine.ts:154`) using the shortest
/// representation (`1`, `1.5`, `2`). Pure, so it is unit tested.
pub fn format_rate(rate: f32) -> String {
    format!("{rate}×")
}

/// Clamps one supplied amplitude to `0…1` (a non-finite value reads `0`, `engine.ts:49`).
pub fn clean_peak(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// The bars' peaks: the first [`MAX_PEAKS`] supplied amplitudes, or the neutral placeholder when
/// none are given (`engine.ts:232-236`). Pure, so it is unit tested.
pub fn peak_values(supplied: &[f32]) -> Vec<f32> {
    if supplied.is_empty() {
        vec![NEUTRAL_PEAK; NEUTRAL_BARS]
    } else {
        supplied
            .iter()
            .take(MAX_PEAKS)
            .map(|n| clean_peak(*n))
            .collect()
    }
}

/// Averages (or repeats) `values` into `count` bars without inventing audio data
/// (`engine.ts:51-55`). Pure, so it is unit tested.
pub fn resample(values: &[f32], count: usize) -> Vec<f32> {
    if count == 0 || values.is_empty() {
        return Vec::new();
    }
    if count == values.len() {
        return values.to_vec();
    }
    (0..count)
        .map(|k| {
            let from = k * values.len() / count;
            let to = ((k + 1) * values.len() / count)
                .max(from + 1)
                .min(values.len());
            let slice = &values[from..to];
            slice.iter().sum::<f32>() / slice.len() as f32
        })
        .collect()
}

/// Valid, de-duplicated playback rates (`0.25…4`, `engine.ts:131-134`). Pure, so it is unit tested.
pub fn valid_rates(values: &[f32]) -> Vec<f32> {
    let mut out: Vec<f32> = Vec::new();
    for &r in values {
        if r.is_finite() && (0.25..=4.0).contains(&r) && !out.iter().any(|x| (*x - r).abs() < 1e-6)
        {
            out.push(r);
        }
    }
    out
}

/// The next rate in the cycle (`available[(index + 1) % available.length]`, `engine.ts:302-305`).
/// Pure, so it is unit tested.
pub fn next_rate(rates: &[f32], current: f32) -> Option<f32> {
    if rates.is_empty() {
        return None;
    }
    let index = rates.iter().position(|r| (*r - current).abs() < 1e-6);
    let next = (index.map(|i| i + 1).unwrap_or(0)) % rates.len();
    rates.get(next).copied()
}

/// Clamps a seek target to the finite duration (`Math.max(0, Math.min(duration, seconds))`,
/// `engine.ts:198`). Pure, so it is unit tested.
pub fn clamp_seek(seconds: f32, duration: f32) -> f32 {
    if duration.is_finite() && duration > 0.0 {
        seconds.clamp(0.0, duration)
    } else {
        0.0
    }
}

/// The `0…1` position of `x` inside the wave rails (14 px on each side) (`engine.ts:283-286`).
/// Pure, so it is unit tested.
pub fn ratio_from_x(x: f32, left: f32, width: f32) -> f32 {
    let usable = (width - 2.0 * WAVE_INSET).max(1.0);
    ((x - left - WAVE_INSET) / usable).clamp(0.0, 1.0)
}

/// A seek in seconds from a pointer x (`engine.ts:278`), clamped to the duration.
pub fn seek_from_x(x: f32, left: f32, width: f32, duration: f32) -> f32 {
    clamp_seek(duration * ratio_from_x(x, left, width), duration)
}

/// A keyboard seek: arrows move [`SEEK_STEP`], Page keys a tenth of the duration, Home/End the
/// ends. Pure, so it is unit tested.
pub fn keyboard_seek(position: f32, duration: f32, delta: f32, page: bool) -> f32 {
    let unit = if page { duration / 10.0 } else { SEEK_STEP };
    clamp_seek(position + delta * unit, duration)
}

fn make_roller(text: &str, theme: &Theme) -> (RollingText, Rgba) {
    let color = theme.colors.text;
    let roller = RollingText::new(text)
        .font_family(theme.typography.ui_family)
        .text_size(px(RATE_FONT_SIZE))
        .line_height(px(16.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(color)
        .duration(RATE_ROLL_DURATION);
    (roller, color)
}

fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let t = t.clamp(0.0, 1.0);
    Rgba {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
}

/// The web SVG pair (`engine.ts:47-48`): a filled triangle for play and two round bars for pause,
/// drawn in the 24 x 24 box, scaled by `scale` (the icon-swap pop) and clipped to the box.
fn transport_glyph(pause: bool, scale: f32, color: Rgba) -> impl IntoElement {
    let hsla: Hsla = color.into();
    canvas(
        move |_, _, _| (),
        move |bounds: Bounds<Pixels>, (), window, _| {
            let w = f32::from(bounds.size.width);
            let h = f32::from(bounds.size.height);
            let s = (w.min(h) / 24.0) * scale;
            if s <= 0.0 {
                return;
            }
            let ox = f32::from(bounds.origin.x) + (w - 24.0 * s) * 0.5;
            let oy = f32::from(bounds.origin.y) + (h - 24.0 * s) * 0.5;
            let map = |x: f32, y: f32| point(px(ox + x * s), px(oy + y * s));
            if pause {
                // `M8 6v12M16 6v12`, stroke-width 2, round caps.
                for x in [8.0_f32, 16.0] {
                    let c = map(x, 12.0);
                    window.paint_quad(quad(
                        Bounds::centered_at(c, size(px(2.0 * s), px(12.0 * s))),
                        px(1.0 * s),
                        hsla,
                        px(0.0),
                        transparent_black(),
                        BorderStyle::default(),
                    ));
                }
            } else {
                // `m9 6 9 6-9 6Z`, filled and stroked (round join).
                let mut fill = PathBuilder::fill();
                fill.move_to(map(9.0, 6.0));
                fill.line_to(map(18.0, 12.0));
                fill.line_to(map(9.0, 18.0));
                fill.close();
                if let Ok(path) = fill.build() {
                    window.paint_path(path, hsla);
                }
                let mut stroke = PathBuilder::stroke(px(2.0 * s));
                stroke.move_to(map(9.0, 6.0));
                stroke.line_to(map(18.0, 12.0));
                stroke.line_to(map(9.0, 18.0));
                stroke.close();
                if let Ok(path) = stroke.build() {
                    window.paint_path(path, hsla);
                }
            }
        },
    )
    .flex_none()
    .size(px(TOGGLE_ICON_SIZE))
}

struct DragGhost;

impl gpui::Render for DragGhost {
    fn render(&mut self, _window: &mut Window, _cx: &mut gpui::Context<Self>) -> impl IntoElement {
        gpui::Empty
    }
}

/// Payload of a waveform drag; identifies which player owns it.
struct WaveDrag(SharedString);

#[derive(Clone, Copy, Default)]
struct BarState {
    on: bool,
    bumped_at: Option<std::time::Instant>,
}

struct PlayState {
    bars: Vec<BarState>,
    head_h: Tween<f32>,
    head_border: Tween<f32>,
    toggle_radius: Tween<f32>,
    rate_pad: Tween<f32>,
    icon_mix: Tween<f32>,
    last_playing: Option<bool>,
    roller: RollingText,
    styled_with: Rgba,
    last_rate: String,
    toggle_hovered: bool,
    track_hovered: bool,
    rate_hovered: bool,
    scrubbing: bool,
    pointer_ratio: Option<f32>,
}

/// A controlled waveform player; see the module docs. The caller owns `position`, `duration`,
/// `status` and `rate` and re-renders from the callbacks.
#[derive(IntoElement)]
pub struct WaveformPlayer {
    id: SharedString,
    theme: Theme,
    peaks: Vec<f32>,
    position: f32,
    duration: f32,
    status: WaveformStatus,
    rate: f32,
    rates: Vec<f32>,
    show_rate: bool,
    #[allow(dead_code)]
    label: SharedString,
    disabled: bool,
    error: Option<SharedString>,
    surface: Option<Rgba>,
    bars: usize,
    width: Option<f32>,
    focusable: bool,
    on_toggle: Option<Rc<ToggleFn>>,
    on_seek: Option<Rc<SeekFn>>,
    on_rate: Option<Rc<RateFn>>,
}

impl WaveformPlayer {
    /// Creates an idle 0-second player with the neutral placeholder wave and rates `[1, 1.5, 2]`.
    pub fn new(id: impl Into<SharedString>, theme: &Theme) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            peaks: Vec::new(),
            position: 0.0,
            duration: 0.0,
            status: WaveformStatus::Idle,
            rate: 1.0,
            rates: vec![1.0, 1.5, 2.0],
            show_rate: true,
            label: "audio".into(),
            disabled: false,
            error: None,
            surface: None,
            bars: DEFAULT_BARS,
            width: None,
            focusable: true,
            on_toggle: None,
            on_seek: None,
            on_rate: None,
        }
    }

    /// Supplied amplitudes (`0…1`, at most [`MAX_PEAKS`]); empty draws the neutral placeholder.
    pub fn peaks(mut self, peaks: impl IntoIterator<Item = f32>) -> Self {
        self.peaks = peaks.into_iter().collect();
        self
    }

    /// Current time in seconds (clamped to `duration` when drawn).
    pub fn position(mut self, seconds: f32) -> Self {
        self.position = seconds;
        self
    }

    /// Total duration in seconds; `0` disables seeking.
    pub fn duration(mut self, seconds: f32) -> Self {
        self.duration = seconds;
        self
    }

    /// Sets [`WaveformStatus::Playing`] / [`WaveformStatus::Paused`] (last call wins).
    pub fn playing(mut self, playing: bool) -> Self {
        self.status = if playing {
            WaveformStatus::Playing
        } else {
            WaveformStatus::Paused
        };
        self
    }

    /// Sets the status directly (loading, ended, error, ...).
    pub fn status(mut self, status: WaveformStatus) -> Self {
        self.status = status;
        self
    }

    /// Marks a failure: the message shows in `--mk-error` (default text when `None`).
    pub fn error_message(mut self, message: impl Into<SharedString>) -> Self {
        self.status = WaveformStatus::Error;
        self.error = Some(message.into());
        self
    }

    /// Current playback rate (shown as `${rate}×`).
    pub fn rate(mut self, rate: f32) -> Self {
        self.rate = rate;
        self
    }

    /// The rates the pill cycles through (default `[1, 1.5, 2]`); fewer than two hides it.
    pub fn rates(mut self, rates: impl IntoIterator<Item = f32>) -> Self {
        self.rates = rates.into_iter().collect();
        self
    }

    /// Hides the rate pill regardless of `rates` (default `true`).
    pub fn show_rate(mut self, show: bool) -> Self {
        self.show_rate = show;
        self
    }

    /// The accessible name the web puts in `aria-label` (accepted; GPUI has no accessibility tree).
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = label.into();
        self
    }

    /// Disables the controls (toggle/rate at 0.5, track at 0.55).
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Overrides the track surface (the voice bubble steps it to `surface-3` / `surface-4`).
    pub fn surface(mut self, surface: Rgba) -> Self {
        self.surface = Some(surface);
        self
    }

    /// Number of bars (`12…72`, default [`DEFAULT_BARS`]); the peaks are averaged into them.
    pub fn bars(mut self, bars: usize) -> Self {
        self.bars = bars.clamp(MIN_BARS, MAX_BARS);
        self
    }

    /// Fixed width in px; without it the player fills its parent.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// The play/pause button was pressed.
    pub fn on_toggle(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(f));
        self
    }

    /// The user seeks to `seconds` (click, drag or keyboard).
    pub fn on_seek(mut self, f: impl Fn(f32, &mut Window, &mut App) + 'static) -> Self {
        self.on_seek = Some(Rc::new(f));
        self
    }

    /// The user asked for another playback rate.
    pub fn on_rate(mut self, f: impl Fn(f32, &mut Window, &mut App) + 'static) -> Self {
        self.on_rate = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for WaveformPlayer {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self {
            id,
            theme,
            peaks,
            position,
            duration,
            status,
            rate,
            rates,
            show_rate,
            label: _,
            disabled,
            error,
            surface,
            bars,
            width,
            focusable,
            on_toggle,
            on_seek,
            on_rate,
        } = self;
        let c = theme.colors;
        let roles = theme.mk_roles();
        let ring = theme.focus_ring();
        let surface = surface.unwrap_or_else(|| rgb(roles.surface_2));
        let duration = if duration.is_finite() && duration > 0.0 {
            duration
        } else {
            0.0
        };
        let position = clamp_seek(position, duration);
        let progress = if duration > 0.0 {
            (position / duration).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let playing = status == WaveformStatus::Playing;
        let seek_disabled = disabled || duration <= 0.0;
        let available = valid_rates(&rates);
        let show_rate = show_rate && available.len() >= 2;
        let rate_text = format_rate(rate);
        let time_text = format!("{} / {}", format_time(position), format_time(duration));
        let message: Option<(SharedString, Rgba)> = match status {
            WaveformStatus::Error => Some((error.unwrap_or_else(|| MESSAGE_ERROR.into()), c.error)),
            WaveformStatus::Loading => Some((MESSAGE_LOADING.into(), c.muted)),
            WaveformStatus::Ended => Some((MESSAGE_ENDED.into(), c.muted)),
            _ => None,
        };
        let count = bars.clamp(MIN_BARS, MAX_BARS);
        let peaks = resample(&peak_values(&peaks), count);

        let el_id = ElementId::from(id.clone());
        let toggle_fid =
            ElementId::NamedChild(Box::new(el_id.clone()), SharedString::new_static("toggle"));
        let track_fid =
            ElementId::NamedChild(Box::new(el_id.clone()), SharedString::new_static("track"));
        let rate_fid =
            ElementId::NamedChild(Box::new(el_id.clone()), SharedString::new_static("rate"));

        let toggle_focus = (!disabled && focusable && on_toggle.is_some())
            .then(|| focus::handle(window, cx, &toggle_fid));
        let track_focus = (!seek_disabled && focusable && on_seek.is_some())
            .then(|| focus::handle(window, cx, &track_fid));
        let rate_focus = (show_rate && !disabled && focusable && on_rate.is_some())
            .then(|| focus::handle(window, cx, &rate_fid));
        let track_focused = track_focus.as_ref().is_some_and(|h| h.is_focused(window));

        let state_key = ElementId::NamedChild(
            Box::new(el_id.clone()),
            SharedString::new_static("mk-waveform-state"),
        );
        let (roller, styled_with) = make_roller(rate_text.as_str(), &theme);
        let state = window.use_keyed_state(state_key, cx, |_, _| PlayState {
            bars: (0..count)
                .map(|i| BarState {
                    on: (i as f32 + 0.5) / count as f32 <= progress,
                    bumped_at: None,
                })
                .collect(),
            head_h: Tween::new(HEAD_REST_HEIGHT),
            head_border: Tween::new(HEAD_BORDER),
            toggle_radius: Tween::new(TOGGLE_RADIUS),
            rate_pad: Tween::new(RATE_PAD),
            icon_mix: Tween::new(1.0),
            last_playing: None,
            roller,
            styled_with,
            last_rate: String::new(),
            toggle_hovered: false,
            track_hovered: false,
            rate_hovered: false,
            scrubbing: false,
            pointer_ratio: None,
        });

        let at = motion::now();
        let reduced = motion::reduced_motion();
        let (
            head_h,
            head_border,
            toggle_radius,
            icon_scale,
            icon_opacity,
            rate_pad,
            scales,
            output,
            preview,
        ) = state.update(cx, |s, _| {
            // Play/pause glyph swap: 0.3 s POP scale-and-fade (blur omitted).
            if s.last_playing != Some(playing) {
                if s.last_playing.is_some() && !reduced {
                    s.icon_mix.set(0.0);
                    s.icon_mix.to_at(1.0, ICON_SWAP_DURATION, ease::POP, at);
                } else {
                    s.icon_mix.set(1.0);
                }
                s.last_playing = Some(playing);
            }
            let mix = s.icon_mix.tick(window);

            let (target_h, target_border) = if s.scrubbing {
                (HEAD_SCRUB_HEIGHT, HEAD_SCRUB_BORDER)
            } else if s.track_hovered && !seek_disabled {
                (HEAD_HOVER_HEIGHT, HEAD_BORDER)
            } else {
                (HEAD_REST_HEIGHT, HEAD_BORDER)
            };
            s.head_h.to(target_h, HEAD_TRANSITION, ease::SWATCH);
            s.head_border
                .to(target_border, HEAD_TRANSITION, ease::SWATCH);
            let head_h = s.head_h.tick(window);
            let head_border = s.head_border.tick(window);

            let target_radius = if s.toggle_hovered && !disabled {
                TOGGLE_HOVER_RADIUS
            } else if playing {
                TOGGLE_PLAYING_RADIUS
            } else {
                TOGGLE_RADIUS
            };
            s.toggle_radius
                .to(target_radius, TOGGLE_RADIUS_DURATION, ease::PLAYFUL);
            let toggle_radius = s.toggle_radius.tick(window);

            let target_pad = if s.rate_hovered && !disabled {
                RATE_PAD_HOVER
            } else {
                RATE_PAD
            };
            s.rate_pad.to(target_pad, RATE_PAD_DURATION, ease::SWATCH);
            let rate_pad = s.rate_pad.tick(window);

            if s.bars.len() != count {
                s.bars = (0..count)
                    .map(|i| BarState {
                        on: (i as f32 + 0.5) / count as f32 <= progress,
                        bumped_at: None,
                    })
                    .collect();
            }
            let animate = !reduced && !s.scrubbing;
            let mut scales = Vec::with_capacity(count);
            for (i, bar) in s.bars.iter_mut().enumerate() {
                let on = (i as f32 + 0.5) / count as f32 <= progress;
                if bar.on != on {
                    bar.on = on;
                    if animate {
                        bar.bumped_at = Some(at);
                    }
                }
                let (scale, running) = bar_scale_at(bar.bumped_at, at);
                if scale == 1.0 {
                    bar.bumped_at = None;
                }
                if running {
                    motion::request_frame(window);
                }
                scales.push(scale);
            }

            if rate_text.as_str() != s.roller.text() {
                if s.last_rate.is_empty() {
                    s.roller.jump_to(rate_text.as_str());
                } else {
                    s.roller.set(rate_text.as_str());
                }
                s.last_rate = rate_text.to_string();
            }
            if c.text != s.styled_with {
                let (roller, styled_with) = make_roller(s.roller.text(), &theme);
                s.roller = roller;
                s.styled_with = styled_with;
            }
            let output = s.roller.element(window);

            let show_preview =
                !disabled && duration > 0.0 && (s.scrubbing || s.track_hovered || track_focused);
            let ratio = s.pointer_ratio.unwrap_or(progress);
            let preview = show_preview.then(|| (ratio, format_time(duration * ratio)));

            (
                head_h,
                head_border,
                toggle_radius,
                0.55 + 0.45 * mix,
                0.3 + 0.7 * mix,
                rate_pad,
                scales,
                output,
                preview,
            )
        });

        let emit_seek = {
            let on_seek = on_seek.clone();
            move |seconds: f32, window: &mut Window, cx: &mut App| {
                if let Some(f) = &on_seek {
                    f(clamp_seek(seconds, duration), window, cx);
                }
            }
        };

        // --- Toggle -------------------------------------------------------------------------
        let toggle_sel = format!("{id}-toggle");
        let mut toggle = div()
            .id(toggle_fid)
            .debug_selector(move || toggle_sel)
            .flex_none()
            .mt(px(4.0))
            .size(px(TOGGLE_SIZE))
            .rounded(px(toggle_radius))
            .bg(c.text)
            .flex()
            .items_center()
            .justify_center()
            .when(disabled, |d| d.opacity(CONTROL_DISABLED_OPACITY));
        if !disabled {
            let on_toggle = on_toggle.clone();
            let st = state.clone();
            toggle = toggle
                .cursor_pointer()
                .on_click(move |_: &ClickEvent, window, cx| {
                    if let Some(f) = &on_toggle {
                        f(window, cx);
                    }
                })
                .on_hover(move |hovered, window, cx| {
                    st.update(cx, |s, _| s.toggle_hovered = *hovered);
                    window.refresh();
                });
        }
        if let Some(handle) = toggle_focus {
            let ring_el =
                focus::ring_element(handle.clone(), format!("{id}-toggle"), toggle_radius, ring);
            toggle = toggle
                .track_focus(&handle)
                .on_action(|_: &FocusNext, window, _| window.focus_next())
                .on_action(|_: &FocusPrev, window, _| window.focus_prev())
                .child(
                    div()
                        .absolute()
                        .top(px(-3.0))
                        .left(px(-3.0))
                        .right(px(-3.0))
                        .bottom(px(-3.0))
                        .child(ring_el),
                );
        }
        toggle = toggle.child(
            div()
                .size(px(TOGGLE_ICON_BOX))
                .flex()
                .items_center()
                .justify_center()
                .opacity(icon_opacity)
                .child(transport_glyph(playing, icon_scale, c.bg)),
        );

        // --- Track --------------------------------------------------------------------------
        let head_w = HEAD_WIDTH + 2.0 * head_border;
        let head_top = (TRACK_HEIGHT - head_h) * 0.5;
        let head = div()
            .absolute()
            .top(px(head_top))
            .left(relative(progress))
            .ml(px(-head_w * 0.5))
            .w(px(head_w))
            .h(px(head_h))
            .rounded(px(HEAD_RADIUS))
            .border(px(head_border))
            .border_color(surface)
            .bg(c.text);

        let preview_el = preview.map(|(ratio, text)| {
            let at = ratio.clamp(PREVIEW_EDGE, 1.0 - PREVIEW_EDGE);
            div()
                .absolute()
                .left(relative(at))
                .bottom(relative(1.0))
                .mb(px(PREVIEW_GAP))
                .w(px(0.0))
                .flex()
                .flex_row()
                .justify_center()
                .child(
                    div()
                        .flex_none()
                        .px(px(PREVIEW_PADDING_X))
                        .py(px(PREVIEW_PADDING_Y))
                        .rounded_full()
                        .bg(Rgba {
                            a: GLASS_INVERSE_ALPHA,
                            ..rgb(roles.glass_inverse)
                        })
                        .text_size(px(PREVIEW_FONT_SIZE))
                        .text_color(rgb(roles.on_glass_inverse))
                        .whitespace_nowrap()
                        .child(text),
                )
        });

        let bars_el = (0..count)
            .map(|i| {
                let on = (i as f32 + 0.5) / count as f32 <= progress;
                let h = ((BAR_LOW + peaks[i] * BAR_SPAN) * scales[i]).clamp(0.04, 1.0);
                div()
                    .flex_1()
                    .min_w(px(1.0))
                    .min_h(px(BAR_MIN_HEIGHT))
                    .h(relative(h))
                    .rounded(px(BAR_RADIUS))
                    .bg(if on { c.text } else { c.outline_soft })
            })
            .collect::<Vec<_>>();

        let wave = div()
            .absolute()
            .top(px(WAVE_TOP))
            .bottom(px(WAVE_TOP))
            .left(px(WAVE_INSET))
            .right(px(WAVE_INSET))
            .flex()
            .items_center()
            .gap(px(BAR_GAP))
            .children(bars_el);

        let head_layer = div()
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(WAVE_INSET))
            .right(px(WAVE_INSET))
            .child(head)
            .when_some(preview_el, |d, p| d.child(p));

        let bounds_cell = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let track_sel = format!("{id}-track");
        let mut track = div()
            .id(track_fid)
            .debug_selector(move || track_sel)
            .block_mouse_except_scroll()
            .relative()
            .w_full()
            .h(px(TRACK_HEIGHT))
            .rounded(px(TRACK_RADIUS))
            .bg(surface)
            .when(seek_disabled, |d| d.opacity(TRACK_DISABLED_OPACITY))
            .when(!seek_disabled, |d| d.cursor_pointer())
            .child(
                canvas(
                    {
                        let bounds_cell = bounds_cell.clone();
                        move |b, _, _| bounds_cell.set(b)
                    },
                    |_, (), _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .child(wave)
            .child(head_layer);

        if let Some(handle) = track_focus {
            let ring_el =
                focus::ring_element(handle.clone(), format!("{id}-track"), TRACK_RADIUS, ring);
            let key = {
                let emit = emit_seek.clone();
                move |delta: f32,
                      page: bool,
                      absolute: Option<f32>,
                      window: &mut Window,
                      cx: &mut App| {
                    let next =
                        absolute.unwrap_or_else(|| keyboard_seek(position, duration, delta, page));
                    if (next - position).abs() > 1e-6 {
                        emit(next, window, cx);
                    }
                }
            };
            let (k_dec, k_inc, k_pgd, k_pgu, k_min, k_max) = (
                key.clone(),
                key.clone(),
                key.clone(),
                key.clone(),
                key.clone(),
                key,
            );
            track = track
                .track_focus(&handle)
                .on_action(|_: &FocusNext, window, _| window.focus_next())
                .on_action(|_: &FocusPrev, window, _| window.focus_prev())
                .key_context(SLIDER_CONTEXT)
                .on_action(move |_: &SliderDecrease, w, cx| k_dec(-1.0, false, None, w, cx))
                .on_action(move |_: &SliderIncrease, w, cx| k_inc(1.0, false, None, w, cx))
                .on_action(move |_: &SliderPageDown, w, cx| k_pgd(-1.0, true, None, w, cx))
                .on_action(move |_: &SliderPageUp, w, cx| k_pgu(1.0, true, None, w, cx))
                .on_action(move |_: &SliderMin, w, cx| k_min(0.0, false, Some(0.0), w, cx))
                .on_action(move |_: &SliderMax, w, cx| k_max(0.0, false, Some(duration), w, cx))
                .child(ring_el);
        }

        if !seek_disabled {
            let st_hover = state.clone();
            let st_move = state.clone();
            let st_down = state.clone();
            let st_up = state.clone();
            let st_up_out = state.clone();
            let st_drag = state.clone();
            let down_bounds = bounds_cell.clone();
            let move_bounds = bounds_cell.clone();
            let drag_bounds = bounds_cell;
            let emit_down = emit_seek.clone();
            let emit_move = emit_seek.clone();
            let drag_id = id.clone();
            let drag_key = id.clone();

            track = track
                .on_hover(move |hovered, window, cx| {
                    st_hover.update(cx, |s, _| {
                        s.track_hovered = *hovered;
                        if !*hovered && !s.scrubbing {
                            s.pointer_ratio = None;
                        }
                    });
                    window.refresh();
                })
                .on_mouse_move(move |e, window, cx| {
                    let b = move_bounds.get();
                    let ratio = ratio_from_x(
                        f32::from(e.position.x),
                        f32::from(b.left()),
                        f32::from(b.size.width),
                    );
                    st_move.update(cx, |s, _| s.pointer_ratio = Some(ratio));
                    window.refresh();
                })
                .on_mouse_down(MouseButton::Left, move |e, window, cx| {
                    let b = down_bounds.get();
                    let ratio = ratio_from_x(
                        f32::from(e.position.x),
                        f32::from(b.left()),
                        f32::from(b.size.width),
                    );
                    st_down.update(cx, |s, _| {
                        s.scrubbing = true;
                        s.pointer_ratio = Some(ratio);
                    });
                    window.refresh();
                    emit_down(duration * ratio, window, cx);
                })
                .on_mouse_up(MouseButton::Left, move |_, window, cx| {
                    st_up.update(cx, |s, _| s.scrubbing = false);
                    window.refresh();
                })
                .on_mouse_up_out(MouseButton::Left, move |_, window, cx| {
                    st_up_out.update(cx, |s, _| s.scrubbing = false);
                    window.refresh();
                })
                .on_drag(WaveDrag(drag_id), |_, _, _, cx| cx.new(|_| DragGhost))
                .on_drag_move::<WaveDrag>(move |ev, window, cx| {
                    if ev.drag(cx).0 == drag_key {
                        let b = drag_bounds.get();
                        let ratio = ratio_from_x(
                            f32::from(ev.event.position.x),
                            f32::from(b.left()),
                            f32::from(b.size.width),
                        );
                        st_drag.update(cx, |s, _| {
                            s.scrubbing = true;
                            s.pointer_ratio = Some(ratio);
                        });
                        emit_move(duration * ratio, window, cx);
                    }
                });
        }

        let time = div()
            .flex_none()
            .text_size(px(TIME_FONT_SIZE))
            .text_color(c.muted)
            .whitespace_nowrap()
            .child(time_text);

        // --- Rate ---------------------------------------------------------------------------
        let rate_sel = format!("{id}-rate");
        let mut rate_btn = div()
            .id(rate_fid)
            .debug_selector(move || rate_sel)
            .flex_none()
            .min_w(px(RATE_MIN_WIDTH))
            .min_h(px(RATE_MIN_HEIGHT))
            .px(px(rate_pad))
            .py(px(6.0))
            .rounded(px(RATE_RADIUS))
            .flex()
            .items_center()
            .justify_center()
            .bg(if state.read(cx).rate_hovered && !disabled {
                mix(surface, c.text, 0.08)
            } else {
                surface
            })
            .when(disabled, |d| d.opacity(CONTROL_DISABLED_OPACITY))
            .child(output);
        if !disabled {
            let on_rate = on_rate.clone();
            let next = next_rate(&available, rate);
            let st = state.clone();
            rate_btn = rate_btn
                .cursor_pointer()
                .on_click(move |_: &ClickEvent, window, cx| {
                    if let (Some(f), Some(next)) = (&on_rate, next) {
                        f(next, window, cx);
                    }
                })
                .on_hover(move |hovered, window, cx| {
                    st.update(cx, |s, _| s.rate_hovered = *hovered);
                    window.refresh();
                });
        }
        if let Some(handle) = rate_focus {
            let ring_el =
                focus::ring_element(handle.clone(), format!("{id}-rate"), RATE_RADIUS, ring);
            rate_btn = rate_btn
                .track_focus(&handle)
                .on_action(|_: &FocusNext, window, _| window.focus_next())
                .on_action(|_: &FocusPrev, window, _| window.focus_prev())
                .child(
                    div()
                        .absolute()
                        .top(px(-3.0))
                        .left(px(-3.0))
                        .right(px(-3.0))
                        .bottom(px(-3.0))
                        .child(ring_el),
                );
        }

        let footer = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(FOOTER_GAP))
            .min_h(px(FOOTER_MIN_HEIGHT))
            .child(time)
            .when(show_rate, |d| d.child(rate_btn));

        let mut body = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(BODY_GAP))
            .child(track)
            .child(footer);
        if let Some((text, color)) = message {
            body = body.child(
                div()
                    .w_full()
                    .min_w_0()
                    .text_size(px(MESSAGE_FONT_SIZE))
                    .line_height(px(MESSAGE_LINE_HEIGHT))
                    .text_color(color)
                    .child(text),
            );
        }

        let content = div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_row()
            .items_start()
            .gap(px(CONTENT_GAP))
            .child(toggle)
            .child(body);

        let root = div()
            .id(el_id)
            .flex()
            .flex_col()
            .min_w_0()
            .font_family(theme.typography.ui_family)
            .text_color(c.text)
            .when_some(width, |d, w| d.w(px(w)))
            .when(width.is_none(), |d| d.w_full())
            .child(content);

        crate::layout_probe::mark(
            root,
            crate::layout_probe::BoxKind::Region,
            id.to_string(),
            false,
        )
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{
        AnyElement, Context, Modifiers, MouseButton, MouseDownEvent, Render, TestAppContext, div,
        px,
    };

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::motion::testing as mtest;
    use crate::testing;

    #[test]
    fn time_rounds_down_and_pads_seconds() {
        assert_eq!(format_time(0.0), "0:00");
        assert_eq!(format_time(6.0), "0:06");
        assert_eq!(format_time(65.9), "1:05");
        assert_eq!(format_time(3661.0), "61:01");
        assert_eq!(format_time(-3.0), "0:00");
        assert_eq!(format_time(f32::NAN), "0:00");
    }

    #[test]
    fn rates_format_and_cycle() {
        assert_eq!(format_rate(1.0), "1×");
        assert_eq!(format_rate(1.5), "1.5×");
        assert_eq!(format_rate(2.0), "2×");
        let rates = valid_rates(&[1.0, 1.5, 2.0]);
        assert_eq!(rates, vec![1.0, 1.5, 2.0]);
        assert_eq!(next_rate(&rates, 1.0), Some(1.5));
        assert_eq!(next_rate(&rates, 2.0), Some(1.0));
        assert_eq!(
            next_rate(&rates, 9.0),
            Some(1.0),
            "unknown starts the cycle"
        );
        // De-duplicates, drops invalid values and keeps only 0.25…4.
        assert_eq!(
            valid_rates(&[1.0, 1.0, 0.1, 5.0, f32::NAN, 1.5]),
            vec![1.0, 1.5]
        );
        assert_eq!(next_rate(&[], 1.0), None);
    }

    #[test]
    fn peaks_clamp_and_cap_at_256() {
        assert_eq!(clean_peak(-0.5), 0.0);
        assert_eq!(clean_peak(1.5), 1.0);
        assert_eq!(clean_peak(f32::NAN), 0.0);
        let many: Vec<f32> = (0..300).map(|i| i as f32 / 300.0).collect();
        let cleaned = peak_values(&many);
        assert_eq!(cleaned.len(), MAX_PEAKS);
        assert!(cleaned.iter().all(|n| (0.0..=1.0).contains(n)));
        // No peaks: the neutral placeholder, never fabricated analysis.
        let neutral = peak_values(&[]);
        assert_eq!(neutral.len(), NEUTRAL_BARS);
        assert!(neutral.iter().all(|n| (*n - NEUTRAL_PEAK).abs() < 1e-6));
    }

    #[test]
    fn resample_averages_without_inventing() {
        assert_eq!(resample(&[0.0, 1.0], 4), vec![0.0, 0.0, 1.0, 1.0]);
        // The web's moving window: (0.2) then (0.4 + 0.6) / 2 = 0.5, exactly like
        // `engine.ts:51-55` (not a perfect partition).
        let out = resample(&[0.2, 0.4, 0.6], 2);
        assert!((out[0] - 0.2).abs() < 1e-6, "{out:?}");
        assert!((out[1] - 0.5).abs() < 1e-6, "{out:?}");
        assert_eq!(resample(&[0.5], 1), vec![0.5]);
        assert_eq!(resample(&[], 4), Vec::<f32>::new());
    }

    #[test]
    fn seeking_maps_inside_the_rails() {
        // left = 14 px rails: 0 at the first rail, the duration at the last.
        assert!((ratio_from_x(114.0, 100.0, 200.0) - 0.0).abs() < 1e-6);
        assert!((ratio_from_x(286.0, 100.0, 200.0) - 1.0).abs() < 1e-6);
        assert!((ratio_from_x(200.0, 100.0, 200.0) - 0.5).abs() < 1e-6);
        assert_eq!(ratio_from_x(0.0, 100.0, 200.0), 0.0, "clamped left");
        assert_eq!(ratio_from_x(999.0, 100.0, 200.0), 1.0, "clamped right");
        assert!((seek_from_x(200.0, 100.0, 200.0, 6.0) - 3.0).abs() < 1e-6);
        assert_eq!(seek_from_x(999.0, 100.0, 200.0, 0.0), 0.0, "no duration");
    }

    #[test]
    fn keyboard_seek_steps_pages_and_clamps() {
        assert!((keyboard_seek(1.0, 6.0, 1.0, false) - 1.1).abs() < 1e-6);
        assert!((keyboard_seek(1.0, 6.0, -1.0, true) - 0.4).abs() < 1e-6);
        assert_eq!(keyboard_seek(6.0, 6.0, 1.0, false), 6.0);
        assert_eq!(keyboard_seek(0.05, 6.0, -1.0, false), 0.0);
        assert_eq!(keyboard_seek(1.0, 0.0, 1.0, false), 0.0, "no duration");
    }

    type BuildFn = Box<dyn Fn(&mut Window, &mut Context<Host>) -> AnyElement>;

    struct Host {
        build: BuildFn,
    }

    impl Render for Host {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .w(px(520.0))
                .p(px(24.0))
                .child((self.build)(window, cx))
        }
    }

    fn open_host(
        cx: &mut TestAppContext,
        build: impl Fn(&mut Window, &mut Context<Host>) -> AnyElement + 'static,
    ) -> (gpui::Entity<Host>, &mut gpui::VisualTestContext) {
        testing::open_window(cx, |_, _| Host {
            build: Box::new(build),
        })
    }

    fn player(t: &Theme, playing: bool) -> WaveformPlayer {
        WaveformPlayer::new("wave", t)
            .peaks(vec![0.2, 0.6, 0.9, 0.4, 0.7, 0.3])
            .duration(6.0)
            .playing(playing)
            .bars(24)
            .width(360.0)
    }

    #[gpui::test]
    fn toggle_click_fires_and_settles_idle(cx: &mut TestAppContext) {
        let _clock = mtest::freeze_clock();
        let _r = mtest::reduced_motion_override(false);
        let t = Theme::dark();
        let hits = Rc::new(Cell::new(0));
        let playing = Rc::new(Cell::new(false));
        let (hits2, playing2) = (hits.clone(), playing);
        let (_h, vcx) = open_host(cx, move |_, _| {
            let (hits3, playing3) = (hits2.clone(), playing2.clone());
            player(&t, playing2.get())
                .on_toggle(move |window, _| {
                    hits3.set(hits3.get() + 1);
                    playing3.set(!playing3.get());
                    window.refresh();
                })
                .into_any_element()
        });
        mtest::assert_idle(vcx);
        testing::click_id(vcx, "wave-toggle");
        assert_eq!(hits.get(), 1);
        mtest::settle(vcx);
        mtest::assert_idle(vcx);
    }

    #[gpui::test]
    fn pointer_seek_maps_and_settles(cx: &mut TestAppContext) {
        let _clock = mtest::freeze_clock();
        let _r = mtest::reduced_motion_override(false);
        let t = Theme::dark();
        let seen = Rc::new(Cell::new(-1.0f32));
        let seen2 = seen.clone();
        let (_h, vcx) = open_host(cx, move |_, _| {
            let seen3 = seen2.clone();
            WaveformPlayer::new("wave", &t)
                .peaks(vec![0.2, 0.6, 0.9])
                .duration(6.0)
                .position(0.0)
                .bars(24)
                .width(360.0)
                .on_seek(move |secs, window, _| {
                    seen3.set(secs);
                    window.refresh();
                })
                .into_any_element()
        });
        mtest::assert_idle(vcx);
        let b = testing::bounds_of(vcx, "wave-track").expect("track bounds");
        vcx.simulate_event(MouseDownEvent {
            button: MouseButton::Left,
            position: b.center(),
            modifiers: Modifiers::none(),
            click_count: 1,
            first_mouse: false,
        });
        vcx.run_until_parked();
        assert!((seen.get() - 3.0).abs() < 0.2, "seeked to {}", seen.get());
        vcx.simulate_mouse_up(b.center(), MouseButton::Left, Modifiers::none());
        mtest::settle(vcx);
        mtest::assert_idle(vcx);
    }

    #[gpui::test]
    fn keyboard_seek_steps_and_ends(cx: &mut TestAppContext) {
        let _clock = mtest::freeze_clock();
        let _r = mtest::reduced_motion_override(false);
        let t = Theme::dark();
        let value = Rc::new(Cell::new(1.0f32));
        let value2 = value.clone();
        let (_h, vcx) = open_host(cx, move |_, _| {
            let v = value2.clone();
            player(&t, false)
                .position(value2.get())
                .on_toggle(|_, _| {})
                .on_seek(move |secs, window, _| {
                    v.set(secs);
                    window.refresh();
                })
                .into_any_element()
        });
        mtest::assert_idle(vcx);
        testing::press(vcx, "tab");
        testing::press(vcx, "tab");
        testing::press(vcx, "right");
        assert!((value.get() - 1.1).abs() < 1e-4, "right {}", value.get());
        testing::press(vcx, "home");
        assert_eq!(value.get(), 0.0);
        testing::press(vcx, "end");
        assert!((value.get() - 6.0).abs() < 1e-4, "end {}", value.get());
        testing::press(vcx, "pageup");
        assert!((value.get() - 6.0).abs() < 1e-4, "page up clamps");
        testing::press(vcx, "pagedown");
        assert!(
            (value.get() - 5.4).abs() < 1e-4,
            "page down {}",
            value.get()
        );
        mtest::settle(vcx);
        mtest::assert_idle(vcx);
    }

    #[gpui::test]
    fn reduced_motion_never_requests_frames(cx: &mut TestAppContext) {
        let _clock = mtest::freeze_clock();
        let _r = mtest::reduced_motion_override(true);
        let t = Theme::dark();
        let playing2 = Rc::new(Cell::new(false));
        let (_h, vcx) = open_host(cx, move |_, _| {
            let p = playing2.clone();
            player(&t, playing2.get())
                .on_toggle(move |window, _| {
                    p.set(!p.get());
                    window.refresh();
                })
                .into_any_element()
        });
        mtest::assert_idle(vcx);
        testing::click_id(vcx, "wave-toggle");
        mtest::assert_idle(vcx);
    }

    #[gpui::test]
    fn player_passes_layout_audit(cx: &mut TestAppContext) {
        let _clock = mtest::freeze_clock();
        let _r = mtest::reduced_motion_override(false);
        let t = Theme::dark();
        let (_h, vcx) = open_host(cx, move |_, _| {
            player(&t, false)
                .position(2.5)
                .status(WaveformStatus::Loading)
                .on_toggle(|_, _| {})
                .on_seek(|_, _, _| {})
                .on_rate(|_, _, _| {})
                .into_any_element()
        });
        mtest::assert_idle(vcx);
        let frame = measure(vcx, 520.0, 220.0);
        let mut bad = Vec::new();
        let at = |s: &str| s.to_string();
        check_texts(&at, &frame.texts, true, &mut bad);
        audit_scene(&at, &frame, "wave", &[], &mut bad);
        assert!(bad.is_empty(), "layout issues: {bad:?}");
    }

    #[gpui::test]
    fn rate_pill_hides_with_one_rate(cx: &mut TestAppContext) {
        let _clock = mtest::freeze_clock();
        let t = Theme::dark();
        let (_h, vcx) = open_host(cx, move |_, _| {
            player(&t, false)
                .rates([1.0])
                .error_message("Fallo de carga")
                .into_any_element()
        });
        mtest::assert_idle(vcx);
        assert!(
            testing::bounds_of(vcx, "wave-rate").is_none(),
            "the rate pill is hidden with one rate"
        );
    }
}
