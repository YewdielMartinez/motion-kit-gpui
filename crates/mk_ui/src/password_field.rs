//! [`PasswordField`]: a masked text field with a show/hide eye and a live strength meter.
//!
//! Ported from the web `components/password-strength`:
//!
//! - **The score** is `score.ts`: length and variety raise it, common passwords, runs (`abc`,
//!   `123`) and repeats (`aaa`) lower it; 0–4 with a label and the requirements met. It is a
//!   heuristic for feedback, not a security guarantee.
//! - **The field** is the kit's [`TextField`] in password mode inside the web `.mk-password-strength`
//!   chrome (52 px, 16 px radius, `surface_3`; `password-strength.css:31-66`): hover
//!   `surface_4`, focus `surface_1` with a 3 px `outline_soft` ring and the mute letter spacing.
//! - **The eye** swaps the mask. Its icon pops 0.7 → 1 in 0.35 s `CLICK` and the slash draws in
//!   0.3 s `power2.out` (`password-strength/engine.ts:189-197`). The eye is a real tab stop
//!   (`Enter` / `Space`), with the standard keyboard ring.
//! - **The meter** has four bars that grow in 0.35 s `SWATCH`, 70 ms apart, and fall in 0.2 s
//!   `power2.in`, 40 ms apart (`engine.ts:146-147`); the level label crossfades (0.12 s out, then
//!   0.25 s `POP` in, `:155-159`); each requirement's check draws itself in 0.35 s (`:168`).
//!
//! Everything is decorative: the text and the score change at once, callbacks fire at once, and a
//! settled field asks for no frames. Under reduced motion the final state is painted instantly.
//!
//! ```ignore
//! let field = cx.new(|cx| PasswordField::new("password", theme, cx).min_length(10));
//! cx.subscribe(&field, |this, _, ev: &PasswordFieldEvent, cx| {
//!     if let PasswordFieldEvent::Changed(score) = ev { this.score = score.score; }
//! })
//! .detach();
//! // in render: `.child(field.clone())`
//! ```

use std::time::{Duration, Instant};

use gpui::{
    App, BoxShadow, Context, ElementId, Entity, EventEmitter, FocusHandle, Focusable, IntoElement,
    ParentElement, Render, Rgba, SharedString, Subscription, Window, div, point, prelude::*, px,
    relative,
};
use mk_theme::{Theme, rgb};

use crate::Tooltip;
use crate::animated_check::AnimatedCheck;
use crate::focus;
use crate::motion::{
    self, DISABLED_OPACITY, DrawPath, Tween, ease, gsap, progress, reduced_motion,
};
use crate::text_field::{FieldSize, TextField, TextFieldEvent};

/// The web strength labels (`score.ts:16`).
pub const STRENGTH_LABELS: [&str; 5] = ["Muy débil", "Débil", "Aceptable", "Fuerte", "Muy fuerte"];

/// A bar grows in 0.35 s `SWATCH` (`engine.ts:146`).
pub const BAR_GROW: Duration = Duration::from_millis(350);
/// Growing bars start 70 ms apart (`engine.ts:146`).
pub const BAR_GROW_STAGGER: Duration = Duration::from_millis(70);
/// A bar falls in 0.2 s `power2.in` (`engine.ts:147`).
pub const BAR_FALL: Duration = Duration::from_millis(200);
/// Falling bars start 40 ms apart (`engine.ts:147`).
pub const BAR_FALL_STAGGER: Duration = Duration::from_millis(40);
/// The label fades out in 0.12 s before the text swaps (`engine.ts:156`).
pub const LABEL_OUT: Duration = Duration::from_millis(120);
/// The new label fades in in 0.25 s `POP` (`engine.ts:158`).
pub const LABEL_IN: Duration = Duration::from_millis(250);
/// The eye pops 0.7 → 1 in 0.35 s `CLICK` (`engine.ts:193`).
pub const EYE_POP: Duration = Duration::from_millis(350);
/// The slash draws in 0.3 s `power2.out` (`engine.ts:194`).
pub const SLASH_DRAW: Duration = Duration::from_millis(300);

const FIELD_HEIGHT: f32 = 52.0;
const FIELD_RADIUS: f32 = 16.0;
const EYE_SIZE: f32 = 40.0;
const EYE_ICON: f32 = 20.0;
const CHECK_SIZE: f32 = 16.0;
const METER_LABEL_WIDTH: f32 = 104.0;

const FAIR: Rgba = Rgba {
    r: 0.910,
    g: 0.639,
    b: 0.090,
    a: 1.0,
};
const GOOD: Rgba = Rgba {
    r: 0.235,
    g: 0.604,
    b: 0.373,
    a: 1.0,
};

// The web eye (`password-strength/engine.ts:34-36`), with the arcs written as cubic curves so the
// kit's `DrawPath` parser can read them (it does not understand SVG `A` / `S`).
const EYE_PATH: &str = "M2.5 12 C5.8 6.2 8.4 5.5 12 5.5 C15.6 5.5 18.2 6.2 21.5 12 \
                        C18.2 17.8 15.6 18.5 12 18.5 C8.4 18.5 5.8 17.8 2.5 12 Z";
const PUPIL_PATH: &str = "M9.2 12 C9.2 10.45 10.45 9.2 12 9.2 C13.55 9.2 14.8 10.45 14.8 12 \
                          C14.8 13.55 13.55 14.8 12 14.8 C10.45 14.8 9.2 13.55 9.2 12 Z";
const SLASH_PATH: &str = "M4 4 L20 20";

/// Which requirements a password meets (`score.ts:11-17`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PasswordChecks {
    pub length: bool,
    pub lower: bool,
    pub upper: bool,
    pub number: bool,
    pub symbol: bool,
}

impl PasswordChecks {
    /// In the meter's order: length, lower, upper, number, symbol.
    pub fn values(self) -> [bool; 5] {
        [
            self.length,
            self.lower,
            self.upper,
            self.number,
            self.symbol,
        ]
    }
}

/// The result of [`score_password`]: 0–4, its label and the checks met.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PasswordScore {
    pub score: u8,
    pub label: SharedString,
    pub checks: PasswordChecks,
}

/// Password strength (pure). `min_length` is the length requirement; the rest follows `score.ts`.
pub fn score_password(value: &str, min_length: usize) -> PasswordScore {
    let min_length = min_length.max(1);
    let checks = PasswordChecks {
        length: value.chars().count() >= min_length,
        lower: value.chars().any(char::is_lowercase),
        upper: value.chars().any(char::is_uppercase),
        number: value.chars().any(char::is_numeric),
        symbol: value
            .chars()
            .any(|c| !c.is_alphanumeric() && !c.is_whitespace()),
    };
    if value.is_empty() {
        return PasswordScore {
            score: 0,
            label: SharedString::default(),
            checks,
        };
    }

    let length = value.chars().count();
    let variety = checks.values()[1..].iter().filter(|met| **met).count();
    let mut points = 0i32;
    if length >= min_length {
        points += 1;
    }
    if length >= min_length + 4 {
        points += 1;
    }
    if length >= min_length + 8 {
        points += 1;
    }
    if variety >= 3 {
        points += 1;
    }
    if variety == 4 {
        points += 1;
    }
    points = points.min(4);
    let lower = value.to_lowercase();
    if has_repeat(&lower) {
        points -= 1;
    }
    if has_run(&lower) {
        points -= 1;
    }
    if length < min_length {
        points = points.min(1);
    }
    if is_common(&lower) {
        points = 0;
    }
    let score = points.clamp(0, 4) as usize;
    PasswordScore {
        score: score as u8,
        label: STRENGTH_LABELS[score].into(),
        checks,
    }
}

fn has_repeat(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    chars.windows(3).any(|w| w[0] == w[1] && w[1] == w[2])
}

fn has_run(text: &str) -> bool {
    let chars: Vec<u32> = text.chars().map(|c| c as u32).collect();
    chars
        .windows(3)
        .any(|w| (w[1] == w[0] + 1 && w[2] == w[1] + 1) || (w[0] == w[1] + 1 && w[1] == w[2] + 1))
}

fn is_common(text: &str) -> bool {
    matches!(
        text,
        "password"
            | "password1"
            | "123456"
            | "1234567"
            | "12345678"
            | "123456789"
            | "1234567890"
            | "qwerty"
            | "qwerty123"
            | "abc123"
            | "111111"
            | "000000"
            | "iloveyou"
            | "admin"
            | "welcome"
            | "letmein"
            | "monkey"
            | "dragon"
            | "contraseña"
            | "contrasena"
            | "secreto"
            | "hola123"
            | "football"
            | "baseball"
            | "sunshine"
            | "princess"
    )
}

/// The component's built-in strings (the web's defaults, Spanish).
#[derive(Clone, Debug)]
pub struct PasswordLabels {
    pub show: SharedString,
    pub hide: SharedString,
    pub invalid: SharedString,
    /// Length, lower, upper, number, symbol.
    pub checks: [SharedString; 5],
}

impl PasswordLabels {
    /// The web defaults with the length requirement interpolated (`engine.ts:44-47`).
    pub fn for_min_length(min_length: usize) -> Self {
        Self {
            show: "Mostrar contraseña".into(),
            hide: "Ocultar contraseña".into(),
            invalid: "Elige una contraseña más fuerte.".into(),
            checks: [
                format!("Al menos {min_length} caracteres").into(),
                "Una minúscula".into(),
                "Una mayúscula".into(),
                "Un número".into(),
                "Un símbolo".into(),
            ],
        }
    }
}

impl Default for PasswordLabels {
    fn default() -> Self {
        Self::for_min_length(8)
    }
}

/// What a [`PasswordField`] tells its owner: each time the text changes, its new strength.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PasswordFieldEvent {
    Changed(PasswordScore),
}

/// A bar that grows or falls, with an optional start delay so several bars stagger. It starts from
/// the value painted now, so a fast edit stays interruptible.
#[derive(Clone, Copy, Debug)]
struct BarAnim {
    from: f32,
    to: f32,
    start: Option<Instant>,
    dur: Duration,
    ease: mk_theme::motion::Ease,
}

impl BarAnim {
    fn new(value: f32) -> Self {
        Self {
            from: value,
            to: value,
            start: None,
            dur: Duration::ZERO,
            ease: ease::SWATCH,
        }
    }

    fn retarget(
        &mut self,
        target: f32,
        dur: Duration,
        curve: mk_theme::motion::Ease,
        delay: Duration,
    ) {
        if (self.to - target).abs() < f32::EPSILON {
            return;
        }
        let at = motion::now();
        let from = self.value_at(at);
        self.from = from;
        self.to = target;
        self.dur = dur;
        self.ease = curve;
        if reduced_motion() {
            self.from = target;
            self.start = None;
        } else {
            self.start = Some(at + delay);
        }
    }

    fn value_at(&self, at: Instant) -> f32 {
        let Some(start) = self.start else {
            return self.to;
        };
        if at <= start {
            return self.from;
        }
        let p = progress(start, self.dur, at);
        if p >= 1.0 {
            self.to
        } else {
            self.from + (self.to - self.from) * self.ease.solve(p)
        }
    }

    fn tick(&self, window: &Window) -> f32 {
        let at = motion::now();
        if let Some(start) = self.start
            && at < start + self.dur
        {
            motion::request_frame(window);
        }
        self.value_at(at)
    }
}

/// The label's two-phase crossfade (0.12 s out, 0.25 s `POP` in).
#[derive(Clone, Debug)]
struct LabelMotion {
    from: SharedString,
    to: SharedString,
    started: Option<Instant>,
}

impl LabelMotion {
    fn new(text: SharedString) -> Self {
        Self {
            from: text.clone(),
            to: text,
            started: None,
        }
    }

    fn set(&mut self, text: SharedString) {
        if self.to == text {
            return;
        }
        self.from = self.to.clone();
        self.to = text;
        self.started = Some(motion::now());
    }

    fn frame(&self, window: &Window) -> (SharedString, f32, f32) {
        let Some(started) = self.started else {
            return (self.to.clone(), 1.0, 0.0);
        };
        let at = motion::now();
        let out = LABEL_OUT.as_secs_f32();
        let fade = LABEL_IN.as_secs_f32();
        let elapsed = at.saturating_duration_since(started).as_secs_f32();
        if reduced_motion() || elapsed >= out + fade {
            return (self.to.clone(), 1.0, 0.0);
        }
        motion::request_frame(window);
        if elapsed < out {
            let p = elapsed / out;
            (self.from.clone(), 1.0 - p, -3.0 * p)
        } else {
            let p = (elapsed - out) / fade;
            let e = ease::POP.solve(p).clamp(0.0, 1.0);
            (self.to.clone(), e, 3.0 * (1.0 - e))
        }
    }
}

/// One requirement: whether it is met, when its check started drawing, and its circle's colour.
#[derive(Clone, Debug)]
struct CheckMotion {
    met: bool,
    started: Option<Instant>,
    bg: Tween<Rgba>,
}

impl CheckMotion {
    fn new(unmet_bg: Rgba) -> Self {
        Self {
            met: false,
            started: None,
            bg: Tween::new(unmet_bg),
        }
    }
}

/// A password input with a show/hide eye and a live strength meter. It is an entity: the inner
/// [`TextField`] owns the text and the undo history; subscribe to [`PasswordFieldEvent`] for the
/// score.
pub struct PasswordField {
    id: SharedString,
    theme: Theme,
    input: Entity<TextField>,
    eye_focus: FocusHandle,
    min_length: usize,
    require_score: Option<u8>,
    labels: Option<PasswordLabels>,
    disabled: bool,
    visible: bool,
    eye_hover: bool,
    result: PasswordScore,
    lit: usize,
    invalid: bool,
    bars: [BarAnim; 4],
    label: LabelMotion,
    checks: [CheckMotion; 5],
    eye_scale: Tween<f32>,
    slash: Tween<f32>,
    input_theme: Theme,
    input_disabled: bool,
    _sub: Subscription,
}

impl EventEmitter<PasswordFieldEvent> for PasswordField {}

impl Focusable for PasswordField {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.read(cx).focus_handle(cx)
    }
}

impl PasswordField {
    /// Creates the field (masked) on the web password-strength chrome.
    pub fn new(id: impl Into<SharedString>, theme: Theme, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| {
            TextField::new(theme, cx)
                .bare()
                .size(FieldSize::Lg)
                .font_size(16.0)
                .password(true)
        });
        let sub = cx.subscribe(&input, |this, _, event: &TextFieldEvent, cx| {
            if *event == TextFieldEvent::Changed {
                this.sync(cx);
            }
        });
        let eye_focus = cx.focus_handle().tab_index(0).tab_stop(true);
        let empty = score_password("", 8);
        Self {
            id: id.into(),
            theme,
            input,
            eye_focus,
            min_length: 8,
            require_score: None,
            labels: None,
            disabled: false,
            visible: false,
            eye_hover: false,
            result: empty.clone(),
            lit: 0,
            invalid: false,
            bars: [BarAnim::new(0.0); 4],
            label: LabelMotion::new(empty.label),
            checks: std::array::from_fn(|_| CheckMotion::new(theme.colors.surface_2)),
            eye_scale: Tween::new(1.0),
            slash: Tween::new(0.0),
            input_theme: theme,
            input_disabled: false,
            _sub: sub,
        }
    }

    /// The length required for the `length` check (default 8).
    pub fn min_length(mut self, length: usize) -> Self {
        self.min_length = length.max(1);
        self
    }

    /// Marks the field invalid while the score is below `score` (the desktop analogue of the web
    /// `setCustomValidity`).
    pub fn require_score(mut self, score: u8) -> Self {
        self.require_score = Some(score.min(4));
        self
    }

    /// Replaces the built-in strings (the level labels stay [`STRENGTH_LABELS`]).
    pub fn labels(mut self, labels: PasswordLabels) -> Self {
        self.labels = Some(labels);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Replaces the text and recomputes the strength (does not animate the field chrome).
    pub fn set_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.input.update(cx, |field, cx| field.set_text(text, cx));
        self.sync(cx);
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.set_text("", cx);
    }

    /// The current text (even while masked).
    pub fn text(&self, cx: &App) -> String {
        self.input.read(cx).text().to_string()
    }

    /// Whether the text is currently masked.
    pub fn is_masked(&self, cx: &App) -> bool {
        self.input.read(cx).is_password()
    }

    pub fn is_visible(&self) -> bool {
        self.visible
    }

    /// The current strength.
    pub fn score(&self) -> u8 {
        self.result.score
    }

    pub fn result(&self) -> &PasswordScore {
        &self.result
    }

    /// Whether `require_score` is not met (an empty password is never invalid).
    pub fn is_invalid(&self) -> bool {
        self.invalid
    }

    /// Shows or hides the text with the web eye animation.
    pub fn toggle_visible(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        self.visible = !self.visible;
        self.input
            .update(cx, |field, cx| field.set_password(!self.visible, cx));
        self.eye_scale.set(0.7);
        self.eye_scale.to(1.0, EYE_POP, ease::CLICK);
        self.slash.to(
            if self.visible { 1.0 } else { 0.0 },
            SLASH_DRAW,
            gsap::POWER2_OUT,
        );
        window.refresh();
        cx.notify();
    }

    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        if self.theme == theme {
            return;
        }
        self.theme = theme;
        self.input
            .update(cx, |field, cx| field.set_theme(theme, cx));
        self.input_theme = theme;
        for check in &mut self.checks {
            let target = if check.met {
                GOOD
            } else {
                theme.colors.surface_2
            };
            check
                .bg
                .to(target, crate::motion::duration::FAST, ease::FLOW);
        }
        cx.notify();
    }

    pub fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        if self.disabled == disabled {
            return;
        }
        self.disabled = disabled;
        self.input
            .update(cx, |field, cx| field.set_disabled(disabled, cx));
        self.input_disabled = disabled;
        cx.notify();
    }

    pub fn set_min_length(&mut self, length: usize, cx: &mut Context<Self>) {
        let length = length.max(1);
        if self.min_length != length {
            self.min_length = length;
            self.sync(cx);
        }
    }

    pub fn focus(&self, window: &mut Window, cx: &App) {
        self.input.read(cx).focus(window);
    }

    fn resolved_labels(&self) -> PasswordLabels {
        self.labels
            .clone()
            .unwrap_or_else(|| PasswordLabels::for_min_length(self.min_length))
    }

    /// Recomputes the score and starts the meter, label and check animations.
    fn sync(&mut self, cx: &mut Context<Self>) {
        let text = self.input.read(cx).text().to_string();
        let result = score_password(&text, self.min_length);
        let level = if text.is_empty() {
            0
        } else {
            usize::from(result.score.max(1))
        };
        let previous = self.lit;
        self.lit = level;
        if level > previous {
            for (offset, index) in (previous..level).enumerate() {
                let delay = BAR_GROW_STAGGER * offset as u32;
                self.bars[index].retarget(1.0, BAR_GROW, ease::SWATCH, delay);
            }
        } else if level < previous {
            for (offset, index) in (level..previous).rev().enumerate() {
                let delay = BAR_FALL_STAGGER * offset as u32;
                self.bars[index].retarget(0.0, BAR_FALL, gsap::POWER2_IN, delay);
            }
        }

        if self.label.to != result.label {
            self.label.set(result.label.clone());
        }
        let unmet = self.theme.colors.surface_2;
        for (check, met) in self.checks.iter_mut().zip(result.checks.values()) {
            if check.met == met {
                continue;
            }
            check.met = met;
            check.started = met.then_some(motion::now());
            check.bg.to(
                if met { GOOD } else { unmet },
                Duration::from_millis(200),
                ease::FLOW,
            );
        }
        self.invalid = !text.is_empty()
            && self
                .require_score
                .is_some_and(|required| result.score < required);
        self.result = result.clone();
        cx.emit(PasswordFieldEvent::Changed(result));
        cx.notify();
    }
}

fn tone_color(score: u8, empty: bool, theme: &Theme) -> Rgba {
    let c = theme.colors;
    if empty {
        c.outline
    } else {
        match score {
            0 | 1 => c.error,
            2 => FAIR,
            3 => GOOD,
            _ => c.accent,
        }
    }
}

fn eye_icon(color: Rgba, scale: f32, slash: f32) -> impl IntoElement {
    let side = (EYE_ICON * scale).max(1.0);
    div()
        .size(px(EYE_ICON))
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .relative()
                .size(px(side))
                .child(DrawPath::svg(24.0, 24.0, EYE_PATH, color).width(px(1.8)))
                .child(DrawPath::svg(24.0, 24.0, PUPIL_PATH, color).width(px(1.8)))
                .child(
                    DrawPath::svg(24.0, 24.0, SLASH_PATH, color)
                        .width(px(1.8))
                        .progress(slash.clamp(0.0, 1.0)),
                ),
        )
}

impl Render for PasswordField {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Keep the inner field in step with the props even if the host forgot the setters.
        if self.theme != self.input_theme {
            let theme = self.theme;
            self.input
                .update(cx, |field, cx| field.set_theme(theme, cx));
            self.input_theme = theme;
        }
        if self.disabled != self.input_disabled {
            let disabled = self.disabled;
            self.input
                .update(cx, |field, cx| field.set_disabled(disabled, cx));
            self.input_disabled = disabled;
        }

        let theme = self.theme;
        let c = theme.colors;
        let ty = theme.typography;
        let roles = theme.mk_roles();
        let ring = theme.focus_ring();
        let focused = self.input.read(cx).is_focused(window) && !self.disabled;
        let empty = self.input.read(cx).is_empty();
        let labels = self.resolved_labels();
        let tone = tone_color(self.result.score, empty, &theme);

        let bar_values: [f32; 4] = std::array::from_fn(|i| self.bars[i].tick(window));
        let (label_text, label_opacity, label_dy) = self.label.frame(window);
        let eye_scale = self.eye_scale.tick(window);
        let slash = self.slash.tick(window);

        // ---- The field ------------------------------------------------------------------
        let bg = if focused { c.surface_1 } else { c.surface_3 };
        let mut shadows: Vec<BoxShadow> = Vec::new();
        if focused {
            shadows.push(BoxShadow {
                color: rgb(roles.outline_soft).into(),
                offset: point(px(0.0), px(0.0)),
                blur_radius: px(0.0),
                spread_radius: px(3.0),
            });
        }
        if self.invalid {
            shadows.push(BoxShadow {
                color: c.error.into(),
                offset: point(px(0.0), px(0.0)),
                blur_radius: px(0.0),
                spread_radius: px(2.0),
            });
        }

        let eye_id = SharedString::from(format!("{}-eye", self.id));
        let eye_element_id = ElementId::from(eye_id);
        let eye_label = if self.visible {
            labels.hide.clone()
        } else {
            labels.show.clone()
        };
        let eye_color = if self.eye_hover && !self.disabled {
            c.text
        } else {
            c.muted
        };
        let mut eye = div()
            .id(eye_element_id.clone())
            .flex_none()
            .size(px(EYE_SIZE))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .when(!self.disabled, |d| d.hover(move |s| s.bg(c.surface_2)))
            .when(self.disabled, |d| d.opacity(DISABLED_OPACITY))
            .on_click(cx.listener(|this, _, window, cx| this.toggle_visible(window, cx)))
            .on_hover(cx.listener(|this, hovered, _, cx| {
                this.eye_hover = *hovered;
                cx.notify();
            }))
            .tooltip(Tooltip::text(&theme, eye_label))
            .child(eye_icon(eye_color, eye_scale, slash));
        if !self.disabled {
            eye = focus::wire(
                eye,
                Some(self.eye_focus.clone()),
                &eye_element_id,
                EYE_SIZE / 2.0,
                ring,
            );
        }

        let field_box = div()
            .relative()
            .w_full()
            .h(px(FIELD_HEIGHT))
            .rounded(px(FIELD_RADIUS))
            .flex()
            .flex_row()
            .items_center()
            .pl(px(17.6))
            .pr(px(6.4))
            .bg(bg)
            .when(!focused && !self.disabled, move |d| {
                d.hover(move |s| s.bg(c.surface_4))
            })
            .when(!shadows.is_empty(), move |d| d.shadow(shadows))
            .child(div().flex_1().min_w(px(0.0)).child(self.input.clone()))
            .child(eye);

        // ---- The meter ------------------------------------------------------------------
        let mut meter = div().w_full().flex().flex_row().items_center().gap(px(6.0));
        for value in bar_values {
            meter = meter.child(
                div()
                    .flex_1()
                    .h(px(6.0))
                    .rounded(px(64.0))
                    .overflow_hidden()
                    .bg(c.surface_3)
                    .child(
                        div()
                            .h_full()
                            .w(relative(value.clamp(0.0, 1.0)))
                            .rounded(px(64.0))
                            .bg(tone),
                    ),
            );
        }
        meter = meter.child(
            div()
                .w(px(METER_LABEL_WIDTH))
                .flex_none()
                .flex()
                .justify_end()
                .child(
                    div()
                        .relative()
                        .top(px(label_dy))
                        .opacity(label_opacity)
                        .text_size(px(13.0))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(tone)
                        .whitespace_nowrap()
                        .child(label_text),
                ),
        );

        // ---- The requirements -----------------------------------------------------------
        let mut checks = div().w_full().flex().flex_row().flex_wrap().gap(px(8.0));
        for (index, check) in self.checks.iter().enumerate() {
            let met = check.met;
            let bg = check.bg.tick(window);
            let text_color = if met { c.text } else { c.muted };
            let icon = div()
                .flex_none()
                .size(px(CHECK_SIZE))
                .rounded_full()
                .bg(bg)
                .flex()
                .items_center()
                .justify_center()
                .when(met, |d| {
                    d.child(
                        AnimatedCheck::new(rgb(0xFFFFFF).into())
                            .size(px(CHECK_SIZE))
                            .stroke_width(px(3.0))
                            .animate_from(check.started),
                    )
                });
            checks = checks.child(
                div()
                    .w(px(160.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.4))
                    .child(icon)
                    .child(
                        div()
                            .text_size(px(13.0))
                            .line_height(px(18.0))
                            .text_color(text_color)
                            .child(labels.checks[index].clone()),
                    ),
            );
        }

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .font_family(ty.ui_family)
            .text_color(c.text)
            .child(field_box)
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .when(self.disabled, |d| d.opacity(DISABLED_OPACITY))
                    .child(meter)
                    .child(checks),
            )
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use std::cell::RefCell;
    use std::rc::Rc;

    use gpui::{Context, IntoElement, Render, TestAppContext, Window, div, px};
    use mk_theme::Theme;

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::layout_probe::{BoxKind, mark};
    use crate::motion::testing::{
        FrameProbe, assert_idle, freeze_clock, reduced_motion_override, settle,
    };
    use crate::testing;

    #[test]
    fn score_follows_the_web_rules() {
        assert_eq!(score_password("", 8).score, 0);
        assert_eq!(score_password("", 8).label.as_ref(), "");
        assert_eq!(score_password("short", 8).score, 0);
        assert_eq!(score_password("mnbvcxzl", 8).score, 1);
        assert_eq!(
            score_password("mnbvcxzl", 8).label.as_ref(),
            "Débil",
            "eight lowercase letters are weak"
        );
        assert_eq!(score_password("Kx9!mQ2zP", 8).score, 3);
        assert_eq!(
            score_password("Kx9!mQ2zPvR5&nT8", 8).score,
            4,
            "long and varied is the best"
        );
        // A run (`abc`) takes one point; `abc12345` keeps only its length point.
        assert_eq!(score_password("abc12345", 8).score, 0);
        assert_eq!(score_password("Abcdefg1!", 8).score, 2);
        // A repeat (`aaa`) takes one point too.
        assert_eq!(score_password("aaaaAAAA1!", 8).score, 2);
        // A common password is always 0, however long.
        assert_eq!(score_password("password", 8).score, 0);
        assert_eq!(score_password("Password1", 8).score, 0);
    }

    #[test]
    fn checks_cover_length_case_digits_and_symbols() {
        let result = score_password("Abcdefg1!", 8);
        assert_eq!(
            result.checks,
            PasswordChecks {
                length: true,
                lower: true,
                upper: true,
                number: true,
                symbol: true,
            }
        );
        let result = score_password("abcdefg", 8);
        assert!(!result.checks.length);
        assert_eq!(result.checks.values(), [false, true, false, false, false]);
        // Accented letters count as letters, not symbols.
        let result = score_password("contraseña", 8);
        assert!(result.checks.lower);
        assert!(!result.checks.symbol);
        assert_eq!(score_password("x", 4).score, 0);
        assert!(!score_password("x", 4).checks.length);
    }

    struct Host {
        field: Entity<PasswordField>,
        last: Rc<RefCell<Vec<(u8, String)>>>,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            mark(
                div().w(px(360.0)).p(px(16.0)).child(mark(
                    div().child(self.field.clone()),
                    BoxKind::Field,
                    "field",
                    false,
                )),
                BoxKind::Region,
                "stage",
                false,
            )
        }
    }

    type Reports = Rc<RefCell<Vec<(u8, String)>>>;

    fn host(
        cx: &mut Context<Host>,
        theme: Theme,
        build: impl FnOnce(PasswordField) -> PasswordField,
    ) -> (Entity<PasswordField>, Reports) {
        let field = cx.new(|cx| build(PasswordField::new("pw", theme, cx)));
        let last: Rc<RefCell<Vec<(u8, String)>>> = Rc::new(RefCell::new(Vec::new()));
        let sink = last.clone();
        cx.subscribe(&field, move |_, _, event: &PasswordFieldEvent, _| {
            let PasswordFieldEvent::Changed(result) = event;
            sink.borrow_mut()
                .push((result.score, result.label.to_string()));
        })
        .detach();
        (field, last)
    }

    #[gpui::test]
    fn typing_scores_the_password_and_animates_then_idles(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = testing::open_window(cx, |_, cx| {
            let (field, last) = host(cx, Theme::dark(), |field| field);
            Host { field, last }
        });
        assert_idle(vcx);
        let field = view.read_with(vcx, |host, _| host.field.clone());
        let last = view.read_with(vcx, |host, _| host.last.clone());

        testing::press(vcx, "tab");
        let probe = FrameProbe::start();
        testing::type_text(vcx, "Kx9!mQ2zP");
        vcx.run_until_parked();
        assert_eq!(field.read_with(vcx, |f, cx| f.text(cx)), "Kx9!mQ2zP");
        assert_eq!(field.read_with(vcx, |f, _| f.score()), 3);
        assert_eq!(
            field.read_with(vcx, |f, _| f.result().label.to_string()),
            "Fuerte"
        );
        assert_eq!(last.borrow().last().cloned(), Some((3, "Fuerte".into())));
        assert!(probe.requested() > 0, "bars, label and checks animate");

        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn the_eye_toggles_the_mask_and_pops(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = testing::open_window(cx, |_, cx| {
            let (field, last) = host(cx, Theme::dark(), |field| field);
            Host { field, last }
        });
        let field = view.read_with(vcx, |host, _| host.field.clone());
        testing::press(vcx, "tab");
        testing::type_text(vcx, "hunter2");
        vcx.run_until_parked();
        assert!(field.read_with(vcx, |f, cx| f.is_masked(cx)));
        assert!(!field.read_with(vcx, |f, _| f.is_visible()));

        let probe = FrameProbe::start();
        testing::click_id(vcx, "pw-eye");
        vcx.run_until_parked();
        assert!(!field.read_with(vcx, |f, cx| f.is_masked(cx)));
        assert!(field.read_with(vcx, |f, _| f.is_visible()));
        assert!(probe.requested() > 0, "the eye pops and the slash draws");
        settle(vcx);
        assert_idle(vcx);

        testing::click_id(vcx, "pw-eye");
        vcx.run_until_parked();
        assert!(field.read_with(vcx, |f, cx| f.is_masked(cx)));
    }

    #[gpui::test]
    fn require_score_marks_the_field_invalid(cx: &mut TestAppContext) {
        let (view, vcx) = testing::open_window(cx, |_, cx| {
            let (field, last) = host(cx, Theme::dark(), |field| field.require_score(3));
            Host { field, last }
        });
        let field = view.read_with(vcx, |host, _| host.field.clone());
        field.update(vcx, |f, cx| f.set_text("abcdefg", cx));
        vcx.run_until_parked();
        assert!(field.read_with(vcx, |f, _| f.is_invalid()));
        field.update(vcx, |f, cx| f.set_text("Kx9!mQ2zPvR5&nT8", cx));
        vcx.run_until_parked();
        assert!(!field.read_with(vcx, |f, _| f.is_invalid()));
        field.update(vcx, |f, cx| f.clear(cx));
        vcx.run_until_parked();
        assert!(
            !field.read_with(vcx, |f, _| f.is_invalid()),
            "empty is never invalid"
        );
    }

    #[gpui::test]
    fn reduced_motion_paints_the_final_state_without_frames(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let (view, vcx) = testing::open_window(cx, |_, cx| {
            let (field, last) = host(cx, Theme::dark(), |field| field);
            Host { field, last }
        });
        let field = view.read_with(vcx, |host, _| host.field.clone());
        testing::press(vcx, "tab");
        testing::type_text(vcx, "Kx9!mQ2zP");
        vcx.run_until_parked();
        assert_eq!(field.read_with(vcx, |f, _| f.score()), 3);
        assert_idle(vcx);

        let probe = FrameProbe::start();
        testing::click_id(vcx, "pw-eye");
        vcx.run_until_parked();
        assert!(!field.read_with(vcx, |f, cx| f.is_masked(cx)));
        probe.assert_none("reduced motion requests no frames");
        assert_idle(vcx);
    }

    #[gpui::test]
    fn the_layout_stays_inside_and_does_not_stack_text(cx: &mut TestAppContext) {
        let (view, vcx) = testing::open_window(cx, |_, cx| {
            let (field, last) = host(cx, Theme::dark(), |field| field);
            Host { field, last }
        });
        let field = view.read_with(vcx, |host, _| host.field.clone());
        field.update(vcx, |f, cx| f.set_text("Abcdefg1!", cx));
        vcx.run_until_parked();

        let frame = measure(vcx, 480.0, 320.0);
        assert!(frame.settled, "the component settles");
        let mut bad = Vec::new();
        check_texts(&|m| format!("layout: {m}"), &frame.texts, false, &mut bad);
        audit_scene(&|m| format!("layout: {m}"), &frame, "stage", &[], &mut bad);
        assert!(bad.is_empty(), "{bad:#?}");
    }
}
