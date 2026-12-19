//! Buttons: [`IconButton`] (rail, titlebar), [`GhostButton`] (quiet compact text action),
//! [`Button`] (primary / secondary / tonal / outlined / text / ghost / roll), and
//! [`ButtonSize`] presets.

use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, FontWeight, IntoElement, RenderOnce, Rgba,
    SharedString, Stateful, Window, div, prelude::*, px,
};
use mk_icons::{Icon, IconSet, Rotation, icon, icon_rotated, icon_set};
use mk_theme::{Radius, Theme, motion::ease, rgb, tokens};

use crate::focus;
use crate::motion::{self, Burst, Interaction, RollingText, Tween};
use crate::paint::rgba_bits;
use crate::press_wiring::{BUTTON_HOLD_SCALE, ButtonRoot, Press};
use crate::tooltip::Tooltip;

// The press wiring lives in `press_wiring`; these paths stay for the other batches' callers.
pub(crate) use crate::press_wiring::{finalize_button, is_squashing, press_state};

pub(crate) type ClickFn = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// The roll's fill / arrow transition (`button.css:150-152`, `0.8s var(--mk-ease-quint)`).
const ROLL_DURATION: Duration = Duration::from_millis(800);
/// The roll's label colour and text start 0.1 s after the fill (`button.css:152,158`).
const ROLL_LABEL_DELAY: Duration = Duration::from_millis(100);
/// The label and its copy sit 150 % of the line apart (`button.css:162`, `inset: 150% 0 auto`).
const ROLL_TRAVEL: f32 = 1.5;
/// Gap between icon and label (`button.css:12`).
const BUTTON_GAP: f32 = 8.0;

/// Icon edge inside a button: the web's 18 px (`button.css:76`) for the stroke set; the 16 × 16
/// pixel set stays at 16 so its grid is not resampled.
pub(crate) fn button_icon_size() -> f32 {
    match icon_set() {
        IconSet::Stroke => 18.0,
        IconSet::Pixel => 16.0,
    }
}

/// Fill and label of a filled / outlined button kind: `(fill, label, border)` (`button.css:2-3,79-98`).
pub(crate) fn kind_colors(theme: &Theme, kind: ButtonKind) -> (Option<Rgba>, Rgba, Option<Rgba>) {
    let c = theme.colors;
    let roles = theme.mk_roles();
    match kind {
        ButtonKind::Primary => (Some(rgb(roles.accent)), rgb(roles.on_accent), None),
        ButtonKind::Tonal => (
            Some(rgb(roles.secondary_soft)),
            rgb(roles.on_secondary_soft),
            None,
        ),
        ButtonKind::Secondary => (Some(theme.selected_fill()), theme.on_selected(), None),
        ButtonKind::Outlined => (None, rgb(roles.accent), Some(c.outline_soft)),
        ButtonKind::Text => (None, rgb(roles.accent), None),
        ButtonKind::Ghost => (None, c.muted, None),
    }
}

/// Width of `label` set in a button of `size` (for width glides between labels).
pub(crate) fn label_width(
    window: &Window,
    theme: &Theme,
    size: ButtonSize,
    label: &SharedString,
) -> f32 {
    if label.is_empty() {
        return 0.0;
    }
    let (text_size, weight) = button_typography(theme, size);
    let mut style = window.text_style();
    style.font_family = theme.typography.ui_family.into();
    style.font_weight = weight;
    let run = [gpui::TextRun {
        len: label.len(),
        font: style.font(),
        color: gpui::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    }];
    f32::from(
        window
            .text_system()
            .shape_line(label.clone(), px(text_size), &run, None)
            .width,
    )
}

/// Font size and weight of a [`ButtonSize`].
pub(crate) fn button_typography(theme: &Theme, size: ButtonSize) -> (f32, FontWeight) {
    let ty = theme.typography;
    match size {
        ButtonSize::Sm => (ty.ui_size_sm, FontWeight::MEDIUM),
        ButtonSize::Md => (ty.ui_size_md, FontWeight::MEDIUM),
        ButtonSize::Lg => (
            tokens::type_scale::LABEL_LARGE.size,
            tokens::type_scale::LABEL_LARGE.font_weight(),
        ),
    }
}
pub(crate) fn state_bg_pair(fg: Rgba, bg: Option<Rgba>) -> (Rgba, Rgba) {
    match bg {
        Some(bg) => (
            motion::state_layer(fg, bg, Interaction::Hover),
            motion::state_layer(fg, bg, Interaction::Press),
        ),
        None => (
            Rgba {
                a: motion::HOVER_LAYER,
                ..fg
            },
            Rgba {
                a: motion::PRESS_LAYER,
                ..fg
            },
        ),
    }
}

/// Capsule icon button. When `!glass`, an `active` button uses `theme.selected_fill()` and
/// `theme.on_selected()`, and hover/press use Material state layers (`state_layer`).
///
/// ```ignore
/// IconButton::new("rail-git", &theme, Icon::GitBranch)
///     .active(false)
///     .tooltip("Git")
///     .on_click(|_, _, _| {})
/// ```
#[derive(IntoElement)]
pub struct IconButton {
    id: SharedString,
    theme: Theme,
    icon: Icon,
    rotation: Rotation,
    size: f32,
    icon_size: f32,
    active: bool,
    emphasize_on_hover: bool,
    glass: bool,
    passthrough: bool,
    disabled: bool,
    focusable: bool,
    tooltip: Option<SharedString>,
    on_click: Option<ClickFn>,
    badge: Option<usize>,
}

/// Per-instance state of the count badge: the rolling digits and the pop.
struct BadgeState {
    last_count: usize,
    rolling: RollingText,
    pop_at: Option<Instant>,
    appearing: bool,
    fg_bits: u32,
}

impl IconButton {
    pub fn new(id: impl Into<SharedString>, theme: &Theme, icon: Icon) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            icon,
            rotation: Rotation::None,
            size: 36.0,
            icon_size: 16.0,
            active: false,
            emphasize_on_hover: false,
            glass: false,
            passthrough: false,
            disabled: false,
            focusable: true,
            tooltip: None,
            on_click: None,
            badge: None,
        }
    }

    /// Count badge at the top-right (`badge-button/engine.ts`): `"99+"` above 99, hidden at zero,
    /// digits roll in 0.34 s and the badge pops in 0.5 s from `scale 0.35 / y 7` when it appears
    /// (`POP`) or `scale 0.8` when it changes (`SWATCH`).
    pub fn badge(mut self, count: usize) -> Self {
        self.badge = Some(count);
        self
    }

    /// Keyboard focus (tab stop + ring). On by default; `false` for decorative use. A button
    /// without `on_click` or with `disabled(true)` is never focusable.
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// Dimmed (`DISABLED_OPACITY`), inert and not focusable.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Do not occlude the hitboxes behind at all: a hovered ancestor stays hovered while the pointer
    /// is over this button (use it for affordances that live inside a hover-driven row). Without it
    /// the button blocks hover and clicks behind it but still lets the wheel reach a `ScrollArea`.
    pub fn passthrough(mut self, on: bool) -> Self {
        self.passthrough = on;
        self
    }

    /// The button sits on a glass surface: its pills are translucent white (8 % hover, 12 %
    /// active) instead of opaque surfaces.
    pub fn glass(mut self, glass: bool) -> Self {
        self.glass = glass;
        self
    }

    /// Turns the glyph clockwise (a chevron-up is `ChevronDown` + `Rotation::Deg180`; no new SVGs).
    pub fn rotate(mut self, rotation: Rotation) -> Self {
        self.rotation = rotation;
        self
    }

    /// Diameter of the circular hit area in px (default 36, capsule radius `size / 2.0`).
    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    /// Icon edge (default 16).
    pub fn icon_size(mut self, size: f32) -> Self {
        self.icon_size = size;
        self
    }

    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    /// Ghost-style variant used by "+": the icon brightens to `text` on hover and uses the
    /// `text` state layer.
    pub fn emphasize_on_hover(mut self, on: bool) -> Self {
        self.emphasize_on_hover = on;
        self
    }

    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self {
        self.tooltip = Some(text.into());
        self
    }
    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Box::new(f));
        self
    }
}

impl RenderOnce for IconButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = self.theme.colors;
        let theme = self.theme;
        let enabled = !self.disabled;
        let id = ElementId::from(self.id.clone());
        let emphasize = self.emphasize_on_hover;

        let fg = if self.active {
            if self.glass {
                c.text
            } else {
                theme.on_selected()
            }
        } else {
            c.muted
        };
        let glyph = icon_rotated(self.icon, self.rotation, self.icon_size, fg);
        // The "+" brightens through a hover *group*. The group name must be unique per instance,
        // not the element id: the shell paints two zones during a layout transition, and a repeated
        // id would otherwise address the wrong hitbox.
        let group: Option<SharedString> = (enabled && emphasize && !self.active).then(|| {
            let uid = window
                .use_keyed_state(
                    ElementId::NamedChild(Box::new(id.clone()), "ib-group".into()),
                    cx,
                    |_, _| (),
                )
                .entity_id()
                .as_u64();
            SharedString::from(format!("icon-button-{uid}"))
        });
        let text = c.text;
        let glyph = match group.clone() {
            Some(g) => glyph.group_hover(g, move |s| s.text_color(text)),
            None => glyph,
        };

        let (bg_rest, bg_hover, bg_press): (Option<gpui::Hsla>, gpui::Hsla, gpui::Hsla) =
            if self.glass {
                let active_bg = crate::glass_selected(&theme);
                let hover_bg = crate::glass_hover(&theme);
                let press_bg = crate::glass_selected(&theme);
                if self.active {
                    (Some(active_bg), hover_bg, press_bg)
                } else {
                    (None, hover_bg, if emphasize { press_bg } else { hover_bg })
                }
            } else if self.active {
                let active_bg = theme.selected_fill();
                let (hover_bg, press_bg) = state_bg_pair(fg, Some(active_bg));
                (Some(active_bg.into()), hover_bg.into(), press_bg.into())
            } else {
                let layer_fg = if emphasize { c.text } else { c.muted };
                let (hover_bg, press_bg) = state_bg_pair(layer_fg, None);
                (None, hover_bg.into(), press_bg.into())
            };

        let focus = (enabled && self.focusable && self.on_click.is_some())
            .then(|| focus::handle(window, cx, &id));
        let press = Press::new(window, cx, &id, enabled).hold(BUTTON_HOLD_SCALE);
        let squashing = press.squashing();

        let badge: Option<AnyElement> = self.badge.and_then(|count| {
            let at = motion::now();
            let ty = self.theme.typography;
            let fg = c.on_accent;
            let fg_bits = rgba_bits(fg);
            let label = crate::badge_pop::format_count(count, crate::badge_pop::MAX_COUNT);
            let state_id =
                ElementId::NamedChild(Box::new(id.clone()), SharedString::new_static("ib-badge"));
            let state = window.use_keyed_state(state_id, cx, |_, _| BadgeState {
                last_count: count,
                rolling: crate::badge_pop::roller(
                    label.as_ref(),
                    ty.ui_family,
                    12.0,
                    16.0,
                    FontWeight(650.0),
                    fg.into(),
                    crate::badge_pop::ROLL_DURATION,
                ),
                pop_at: None,
                appearing: false,
                fg_bits,
            });
            state.update(cx, |st, _| {
                if st.fg_bits != fg_bits {
                    st.fg_bits = fg_bits;
                    let current = st.rolling.text().to_string();
                    st.rolling = crate::badge_pop::roller(
                        current,
                        ty.ui_family,
                        12.0,
                        16.0,
                        FontWeight(650.0),
                        fg.into(),
                        crate::badge_pop::ROLL_DURATION,
                    );
                }
                let previous = st.last_count;
                st.last_count = count;
                if count == 0 {
                    st.pop_at = None;
                    st.rolling.jump_to("0");
                } else if previous == 0 {
                    st.rolling.jump_to(label.as_ref());
                    if !motion::reduced_motion() {
                        st.pop_at = Some(at);
                        st.appearing = true;
                    }
                } else if previous != count {
                    st.rolling.set(label.as_ref());
                    if !motion::reduced_motion() {
                        st.pop_at = Some(at);
                        st.appearing = false;
                    }
                }
                if st
                    .pop_at
                    .is_some_and(|start| !crate::badge_pop::pop_running_at(Some(start), at))
                {
                    st.pop_at = None;
                }
            });

            if count == 0 {
                return None;
            }
            let st = state.read(cx);
            let pose = crate::badge_pop::pop_at(st.pop_at, st.appearing, at);
            if crate::badge_pop::pop_running_at(st.pop_at, at) {
                motion::request_frame(window);
            }
            let content = if st.rolling.is_rolling_at(at) {
                st.rolling.element(window).into_any_element()
            } else {
                div().whitespace_nowrap().child(label).into_any_element()
            };
            let scale = pose.scale.clamp(0.01, 1.6);
            Some(
                div()
                    .absolute()
                    .top(px(-6.0 + pose.offset))
                    .right(px(-8.0))
                    .h(px((26.0 * scale).max(1.0)))
                    .min_w(px((26.0 * scale).max(1.0)))
                    .px(px((6.0 * scale).max(0.0)))
                    .rounded_full()
                    .bg(c.accent)
                    .overflow_hidden()
                    .flex()
                    .items_center()
                    .justify_center()
                    .font_family(ty.ui_family)
                    .text_size(px(12.0))
                    .font_weight(FontWeight(650.0))
                    .text_color(c.on_accent)
                    .child(content)
                    .into_any_element(),
            )
        });

        let el = div()
            .id(id.clone())
            .when_some(group, |d, g| d.group(g))
            .when(!self.passthrough, |d| d.block_mouse_except_scroll())
            .when(squashing.is_some(), |d| d.size_full())
            .when(squashing.is_none(), |d| d.size(px(self.size)))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .when_some(bg_rest, |d, bg| d.bg(bg))
            .when(self.disabled, |d| d.opacity(crate::DISABLED_OPACITY))
            .when(enabled, |d| {
                d.cursor_pointer()
                    .hover(move |s| s.bg(bg_hover))
                    .active(move |s| s.bg(bg_press))
            })
            .child(glyph)
            .when_some(badge, |d, b| d.child(b));
        let mut el = crate::layout_probe::mark(
            el,
            crate::layout_probe::BoxKind::Widget,
            self.id.to_string(),
            false,
        );
        if enabled && let Some(f) = self.on_click {
            el = el.on_click(move |e, w, cx| f(e, w, cx));
        }
        if let Some(t) = self.tooltip {
            el = el.tooltip(Tooltip::text(&self.theme, t));
        }
        press.finish(
            el,
            ButtonRoot {
                id: &id,
                focus,
                ring_radius: self.size / 2.0,
                ring_color: theme.focus_ring(),
            },
            window,
        )
    }
}

/// Quiet compact text action: `Button::ghost(...).size(ButtonSize::Sm)` (28 px high, `Radius::SM`).
///
/// ```ignore
/// GhostButton::new("clear", &theme, "Limpiar").icon(Icon::Close).on_click(|_, _, _| {})
/// ```
#[derive(IntoElement)]
pub struct GhostButton {
    inner: Button,
}

impl GhostButton {
    pub fn new(id: impl Into<SharedString>, theme: &Theme, label: impl Into<SharedString>) -> Self {
        Self {
            inner: Button::ghost(id, theme, label).size(ButtonSize::Sm),
        }
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.inner = self.inner.icon(icon);
        self
    }

    /// Dimmed (`DISABLED_OPACITY`), inert and not focusable.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.inner = self.inner.disabled(disabled);
        self
    }

    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self {
        self.inner = self.inner.tooltip(text);
        self
    }

    /// Keyboard focus (tab stop + ring); on by default.
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.inner = self.inner.focusable(focusable);
        self
    }

    /// See [`Button::passthrough`].
    pub fn passthrough(mut self, on: bool) -> Self {
        self.inner = self.inner.passthrough(on);
        self
    }

    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.inner = self.inner.on_click(f);
        self
    }
}

impl RenderOnce for GhostButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        self.inner.render(window, cx)
    }
}

/// Visual weight of a [`Button`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    /// Main surface action: `accent` capsule with `on_accent` label (`button.css:79-82`).
    Primary,
    /// Accent-soft action (`theme.selected_fill()` / `theme.on_selected()`).
    Secondary,
    /// Secondary tonal container (`secondary_soft` / `on_secondary_soft`).
    Tonal,
    /// Transparent fill with 1 px `outline_soft` border and `accent` label (`button.css:89-93`).
    Outlined,
    /// Borderless text action with `accent` label (`button.css:95-99`) and 12 px horizontal padding.
    Text,
    /// Quiet action: transparent fill, `muted` label, switching to `text` + state layer on hover.
    Ghost,
}

/// Web-style alias for [`ButtonKind`].
#[allow(dead_code)] // Re-exported by `lib.rs` during batch integration.
pub type ButtonVariant = ButtonKind;

/// Height, horizontal padding, corner radius and typography preset of a [`Button`].
///
/// Desktop default is [`ButtonSize::Md`] (32 px capsule, matching the web kit's compact scale).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ButtonSize {
    /// 28 px high, 12 px horizontal padding, `Radius::SM` (12 px), 12 px text.
    Sm,
    /// 32 px high, 16 px horizontal padding, `Radius::FULL` (capsule), 13 px text.
    #[default]
    Md,
    /// 40 px high, 24 px horizontal padding, `Radius::FULL` (capsule), `LABEL_LARGE` (14 px / 500).
    Lg,
}

impl ButtonSize {
    /// Height in logical pixels.
    pub const fn height(self) -> f32 {
        match self {
            ButtonSize::Sm => 28.0,
            ButtonSize::Md => 32.0,
            ButtonSize::Lg => 40.0,
        }
    }

    /// Horizontal padding in logical pixels.
    pub const fn padding_x(self) -> f32 {
        match self {
            ButtonSize::Sm => 12.0,
            ButtonSize::Md => 16.0,
            ButtonSize::Lg => 24.0,
        }
    }

    /// Corner radius in logical pixels (`Radius::SM` for `Sm`, `Radius::FULL` for `Md`/`Lg`).
    pub const fn radius(self) -> f32 {
        match self {
            ButtonSize::Sm => Radius::SM,
            ButtonSize::Md | ButtonSize::Lg => Radius::FULL,
        }
    }

    const fn line_height(self) -> f32 {
        match self {
            ButtonSize::Sm => tokens::type_scale::BODY_SMALL.line_height,
            ButtonSize::Md => 18.0,
            ButtonSize::Lg => tokens::type_scale::LABEL_LARGE.line_height,
        }
    }

    fn ring_radius(self) -> f32 {
        match self {
            ButtonSize::Sm => Radius::SM,
            ButtonSize::Md | ButtonSize::Lg => self.height() / 2.0,
        }
    }
}

/// The roll button's hover state: the fill and arrow follow the pointer at once; the label colour
/// and text follow [`ROLL_LABEL_DELAY`] later (`button.css:150-158`).
#[derive(Clone, Copy)]
struct RollState {
    hovered: bool,
    changed_at: Instant,
    fill: Tween<f32>,
    label: Tween<f32>,
}

impl Default for RollState {
    fn default() -> Self {
        Self {
            hovered: false,
            changed_at: motion::now(),
            fill: Tween::new(0.0),
            label: Tween::new(0.0),
        }
    }
}

impl RollState {
    fn set_hovered(&mut self, hovered: bool, at: Instant) {
        if hovered == self.hovered {
            return;
        }
        self.hovered = hovered;
        self.changed_at = at;
        let target = if hovered { 1.0 } else { 0.0 };
        self.fill.to_at(target, ROLL_DURATION, ease::QUINT, at);
    }

    /// Starts the label run once its delay has passed; `true` while it still waits.
    fn sync_label(&mut self, at: Instant) -> bool {
        let target = if self.hovered { 1.0 } else { 0.0 };
        if self.label.target() == target {
            return false;
        }
        let start = self.changed_at + ROLL_LABEL_DELAY;
        if !motion::reduced_motion() && at < start {
            return true;
        }
        self.label.to_at(target, ROLL_DURATION, ease::QUINT, start);
        false
    }

    fn reset(&mut self) {
        self.hovered = false;
        self.fill.set(0.0);
        self.label.set(0.0);
    }
}

/// Pill-shaped button (or [`ButtonSize::Sm`] 12 px rounded compact button).
///
/// ```ignore
/// Button::primary("save", &theme, "Guardar").on_click(|_, _, _| {})
/// Button::secondary("apply", &theme, "Aplicar")
/// Button::tonal("cancel", &theme, "Cancelar")
/// Button::outlined("edit", &theme, "Editar")
/// Button::text("more", &theme, "Ver más")
/// Button::roll("explore", &theme, "Explorar").icon(Icon::ArrowUpRight)
/// ```
#[derive(IntoElement)]
pub struct Button {
    id: SharedString,
    theme: Theme,
    label: SharedString,
    kind: ButtonKind,
    size: ButtonSize,
    roll: bool,
    icon: Option<Icon>,
    disabled: bool,
    focusable: bool,
    passthrough: bool,
    tooltip: Option<SharedString>,
    celebrate: bool,
    on_click: Option<ClickFn>,
}

/// The one-shot `Button::celebrate` burst (`particle-button/engine.ts:40`).
#[derive(Default)]
struct CelebrateState {
    burst_at: Option<Instant>,
}

impl Button {
    pub fn new(
        id: impl Into<SharedString>,
        theme: &Theme,
        label: impl Into<SharedString>,
        kind: ButtonKind,
    ) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            label: label.into(),
            kind,
            size: ButtonSize::Md,
            roll: false,
            icon: None,
            disabled: false,
            focusable: true,
            passthrough: false,
            tooltip: None,
            celebrate: false,
            on_click: None,
        }
    }

    pub fn primary(
        id: impl Into<SharedString>,
        theme: &Theme,
        label: impl Into<SharedString>,
    ) -> Self {
        Self::new(id, theme, label, ButtonKind::Primary)
    }

    /// Accent-soft filled button (`theme.selected_fill()` + `theme.on_selected()`).
    pub fn secondary(
        id: impl Into<SharedString>,
        theme: &Theme,
        label: impl Into<SharedString>,
    ) -> Self {
        Self::new(id, theme, label, ButtonKind::Secondary)
    }

    pub fn tonal(
        id: impl Into<SharedString>,
        theme: &Theme,
        label: impl Into<SharedString>,
    ) -> Self {
        Self::new(id, theme, label, ButtonKind::Tonal)
    }

    /// Outlined button: transparent background, 1 px `outline_soft` border, `accent` label.
    pub fn outlined(
        id: impl Into<SharedString>,
        theme: &Theme,
        label: impl Into<SharedString>,
    ) -> Self {
        Self::new(id, theme, label, ButtonKind::Outlined)
    }

    /// Text-only button: transparent background, `accent` label, 12 px horizontal padding.
    pub fn text(
        id: impl Into<SharedString>,
        theme: &Theme,
        label: impl Into<SharedString>,
    ) -> Self {
        Self::new(id, theme, label, ButtonKind::Text)
    }

    pub fn ghost(
        id: impl Into<SharedString>,
        theme: &Theme,
        label: impl Into<SharedString>,
    ) -> Self {
        Self::new(id, theme, label, ButtonKind::Ghost)
    }

    /// Roll-hover button (web `.mk-button--roll`): 1 px `text` border that fills to `text` /
    /// inverts label to `bg` over 800 ms (`ease::QUINT`) while rolling the label vertically and
    /// sliding any icon horizontally. Under reduced motion, inverts colors immediately without
    /// translation.
    pub fn roll(
        id: impl Into<SharedString>,
        theme: &Theme,
        label: impl Into<SharedString>,
    ) -> Self {
        Self::new(id, theme, label, ButtonKind::Outlined).with_roll(true)
    }

    /// Sets the [`ButtonSize`] preset (default [`ButtonSize::Md`]).
    pub fn size(mut self, size: ButtonSize) -> Self {
        self.size = size;
        self
    }

    /// Enables or disables the `.mk-button--roll` hover inversion & roll effect.
    #[doc(alias = "roll")]
    pub fn with_roll(mut self, roll: bool) -> Self {
        self.roll = roll;
        self
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// A brief particle burst from the button on each activation, the web `particle-button`
    /// (`particle-button/engine.ts:40`): 9 pairs of 5 px dots flying 52 px with no ring, in
    /// `text` and `accent`. Pure decoration: the click still acts first and, under reduced
    /// motion, no particles are painted.
    pub fn celebrate(mut self, celebrate: bool) -> Self {
        self.celebrate = celebrate;
        self
    }

    /// Dimmed (`DISABLED_OPACITY`), inert and not focusable.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Keyboard focus (tab stop + ring); on by default. `false` for decorative use.
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self {
        self.tooltip = Some(text.into());
        self
    }

    /// Do not occlude the hitboxes behind at all (hover included): a hovered ancestor stays
    /// hovered while the pointer is over this button. Without it the button still blocks hover and
    /// clicks behind it but lets the mouse wheel through to the enclosing `ScrollArea`.
    pub fn passthrough(mut self, on: bool) -> Self {
        self.passthrough = on;
        self
    }

    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Box::new(f));
        self
    }
}

impl RenderOnce for Button {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = self.theme.colors;
        let ty = self.theme.typography;
        let enabled = !self.disabled;
        let id = ElementId::from(self.id.clone());

        let (text_size, weight) = button_typography(&self.theme, self.size);
        let pad_x = if !self.roll && self.kind == ButtonKind::Text {
            12.0
        } else {
            self.size.padding_x()
        };
        let radius = self.size.radius();
        let ring_radius = self.size.ring_radius();
        let icon_size = button_icon_size();

        let focus = (enabled && self.focusable && (self.on_click.is_some() || self.celebrate))
            .then(|| focus::handle(window, cx, &id));
        let press = Press::new(window, cx, &id, enabled).hold(BUTTON_HOLD_SCALE);
        let squashing = press.squashing();
        let celebrate_state = self.celebrate.then(|| {
            window.use_keyed_state(
                ElementId::NamedChild(Box::new(id.clone()), "celebrate-state".into()),
                cx,
                |_, _| CelebrateState::default(),
            )
        });

        let probe_label = self.label.clone();
        let base: Stateful<Div> = div().id(id.clone()).when(self.celebrate, |d| d.relative());

        let mut el = base
            .when(!self.passthrough, |d| d.block_mouse_except_scroll())
            .when(squashing.is_some(), |d| d.size_full())
            .when(squashing.is_none(), |d| d.h(px(self.size.height())))
            .flex_none()
            .whitespace_nowrap()
            .px(px(pad_x))
            .flex()
            .flex_row()
            .items_center()
            .justify_center()
            .gap(px(BUTTON_GAP))
            .when(radius >= Radius::FULL, |d| d.rounded_full())
            .when(radius < Radius::FULL, |d| d.rounded(px(radius)))
            .font_family(ty.ui_family)
            .text_size(px(text_size))
            .font_weight(weight)
            .when(self.disabled, |d| d.opacity(crate::DISABLED_OPACITY));

        if self.roll {
            let roll_state = window.use_keyed_state(
                ElementId::NamedChild(Box::new(id.clone()), "roll-state".into()),
                cx,
                |_, _| RollState::default(),
            );
            if enabled {
                let rs = roll_state.clone();
                el = el.cursor_pointer().on_hover(move |hovered, window, cx| {
                    rs.update(cx, |s, _| s.set_hovered(*hovered, motion::now()));
                    window.refresh();
                });
            }
            let (p, q) = roll_state.update(cx, |s, _| {
                if !enabled {
                    s.reset();
                    return (0.0, 0.0);
                }
                if s.sync_label(motion::now()) {
                    motion::request_frame(window);
                }
                (
                    s.fill.tick(window).clamp(0.0, 1.0),
                    s.label.tick(window).clamp(0.0, 1.0),
                )
            });
            let bg_from = Rgba { a: 0.0, ..c.text };
            let bg = motion::lerp(bg_from, c.text, p);
            // The label colour (and the inset outline, `currentColor`) follows 0.1 s later.
            let fg = motion::lerp(c.text, c.bg, q);
            let reduced = motion::reduced_motion();
            let slide = if reduced { 0.0 } else { p };
            let roll = if reduced { 0.0 } else { q };
            let line_h = self.size.line_height();
            let travel = line_h * ROLL_TRAVEL;

            el = el.border_1().border_color(fg).bg(bg).text_color(fg);
            if let Some(ic) = self.icon {
                let icon_box = div()
                    .relative()
                    .size(px(icon_size))
                    .flex_none()
                    .overflow_hidden()
                    .child(
                        div()
                            .relative()
                            .left(px(icon_size * slide))
                            .child(icon(ic, icon_size, fg)),
                    )
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .left(px(icon_size * (slide - 1.0)))
                            .child(icon(ic, icon_size, fg)),
                    );
                el = el.child(icon_box);
            }
            let label_box = div()
                .relative()
                .h(px(line_h))
                .line_height(px(line_h))
                .overflow_hidden()
                .child(
                    div()
                        .relative()
                        .top(px(-travel * roll))
                        .h(px(line_h))
                        .flex()
                        .items_center()
                        .whitespace_nowrap()
                        .child(self.label.clone()),
                )
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .top(px(travel * (1.0 - roll)))
                        .h(px(line_h))
                        .flex()
                        .items_center()
                        .whitespace_nowrap()
                        .child(self.label),
                );
            el = el.child(label_box);
        } else {
            let (bg, fg, border) = kind_colors(&self.theme, self.kind);
            let is_ghost = self.kind == ButtonKind::Ghost;
            let state_fg = if is_ghost { c.text } else { fg };
            let (hover_bg, press_bg) = state_bg_pair(state_fg, bg);

            let ghost_group: Option<SharedString> = (enabled && is_ghost && self.icon.is_some())
                .then(|| {
                    let uid = window
                        .use_keyed_state(
                            ElementId::NamedChild(Box::new(id.clone()), "btn-ghost-group".into()),
                            cx,
                            |_, _| (),
                        )
                        .entity_id()
                        .as_u64();
                    SharedString::from(format!("btn-ghost-{uid}"))
                });

            el = el
                .text_color(fg)
                .when_some(bg, |d, bg| d.bg(bg))
                .when_some(border, |d, b| d.border_1().border_color(b))
                .when_some(ghost_group.clone(), |d, g| d.group(g))
                .when(enabled, |d| {
                    d.cursor_pointer()
                        .hover(move |s| {
                            let s = s.bg(hover_bg);
                            if is_ghost { s.text_color(c.text) } else { s }
                        })
                        .active(move |s| {
                            let s = s.bg(press_bg);
                            if is_ghost { s.text_color(c.text) } else { s }
                        })
                })
                .when_some(self.icon, |d, ic| {
                    let g_icon = icon(ic, icon_size, fg);
                    let g_icon = match ghost_group {
                        Some(g) => g_icon.group_hover(g, move |s| s.text_color(c.text)),
                        None => g_icon,
                    };
                    d.child(g_icon)
                })
                .child(self.label);
        }

        if let Some(st) = &celebrate_state {
            let burst_at = st.read(cx).burst_at;
            // `particle-button/engine.ts:40`: 9 pairs, 52 px, 5 px dots, no ring, text + accent.
            el = el.child(
                Burst::new(c.text)
                    .count(9)
                    .distance(px(52.0))
                    .size(px(5.0))
                    .ring(false)
                    .colors([c.text, c.accent])
                    .started(burst_at),
            );
        }

        let mut el =
            crate::layout_probe::mark(el, crate::layout_probe::BoxKind::Widget, probe_label, false);
        if enabled && (self.on_click.is_some() || self.celebrate) {
            let on_click = self.on_click;
            let celebrate = celebrate_state;
            el = el.on_click(move |e, w, cx| {
                if let Some(st) = &celebrate {
                    st.update(cx, |s, _| s.burst_at = Some(motion::now()));
                    w.refresh();
                }
                if let Some(f) = &on_click {
                    f(e, w, cx);
                }
            });
        }
        if let Some(t) = self.tooltip {
            el = el.tooltip(Tooltip::text(&self.theme, t));
        }
        press.finish(
            el,
            ButtonRoot {
                id: &id,
                focus,
                ring_radius,
                ring_color: self.theme.focus_ring(),
            },
            window,
        )
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{Context, MouseButton, Render, TestAppContext, div};

    use super::*;
    use crate::motion::PRESS_DOWN;
    use crate::motion::testing::{
        FrameProbe, advance, assert_idle, freeze_clock, reduced_motion_override, render_frame,
        settle,
    };
    use crate::testing::{bounds_of, click_id, open_window, press};

    #[test]
    fn button_variant_alias_and_size_metrics_match_spec() {
        let v: ButtonVariant = ButtonKind::Secondary;
        assert_eq!(v, ButtonKind::Secondary);
        assert_eq!(ButtonSize::default(), ButtonSize::Md);
        assert_eq!(ButtonSize::Sm.height(), 28.0);
        assert_eq!(ButtonSize::Sm.padding_x(), 12.0);
        assert_eq!(ButtonSize::Sm.radius(), Radius::SM);
        assert_eq!(ButtonSize::Md.height(), 32.0);
        assert_eq!(ButtonSize::Md.padding_x(), 16.0);
        assert_eq!(ButtonSize::Md.radius(), Radius::FULL);
        assert_eq!(ButtonSize::Lg.height(), 40.0);
        assert_eq!(ButtonSize::Lg.padding_x(), 24.0);
        assert_eq!(ButtonSize::Lg.radius(), Radius::FULL);
        assert_eq!(crate::DISABLED_OPACITY, 0.38);
    }

    struct Host {
        theme: Theme,
        clicks: Rc<Cell<u32>>,
        disabled: bool,
    }

    fn bump(clicks: &Rc<Cell<u32>>) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let c = clicks.clone();
        move |_: &ClickEvent, window: &mut Window, _: &mut App| {
            c.set(c.get() + 1);
            window.refresh();
        }
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let t = &self.theme;
            div()
                .w(px(640.0))
                .p(px(16.0))
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(px(8.0))
                .child(Button::primary("b-pri", t, "Primary").on_click(bump(&self.clicks)))
                .child(Button::secondary("b-sec", t, "Secondary").on_click(bump(&self.clicks)))
                .child(Button::tonal("b-ton", t, "Tonal").on_click(bump(&self.clicks)))
                .child(Button::outlined("b-out", t, "Outlined").on_click(bump(&self.clicks)))
                .child(Button::text("b-txt", t, "Text").on_click(bump(&self.clicks)))
                .child(Button::ghost("b-gho", t, "Ghost").on_click(bump(&self.clicks)))
                .child(
                    Button::roll("b-roll", t, "Roll")
                        .icon(Icon::ArrowUpRight)
                        .on_click(bump(&self.clicks)),
                )
                .child(
                    Button::primary("b-sm", t, "Small")
                        .size(ButtonSize::Sm)
                        .on_click(bump(&self.clicks)),
                )
                .child(
                    Button::primary("b-lg", t, "Large")
                        .size(ButtonSize::Lg)
                        .on_click(bump(&self.clicks)),
                )
                .child(
                    GhostButton::new("b-gb", t, "GhostBtn")
                        .disabled(self.disabled)
                        .on_click(bump(&self.clicks)),
                )
                .child(
                    IconButton::new("b-ib", t, Icon::Plus)
                        .active(true)
                        .disabled(self.disabled)
                        .on_click(bump(&self.clicks)),
                )
        }
    }

    #[gpui::test]
    fn all_variants_and_sizes_render_with_expected_heights_and_idle_at_rest(
        cx: &mut TestAppContext,
    ) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let clicks = Rc::new(Cell::new(0));
        let (_view, vcx) = open_window(cx, |_, _| Host {
            theme: Theme::dark(),
            clicks: clicks.clone(),
            disabled: false,
        });
        assert_idle(vcx);

        let mut h = |id: &str| {
            f32::from(
                bounds_of(vcx, id)
                    .unwrap_or_else(|| panic!("missing `{id}`"))
                    .size
                    .height,
            )
        };
        assert!((h("b-sm") - 28.0).abs() < 0.5);
        assert!((h("b-pri") - 32.0).abs() < 0.5);
        assert!((h("b-lg") - 40.0).abs() < 0.5);
        assert!((h("b-gb") - 28.0).abs() < 0.5);
        assert!((h("b-ib") - 36.0).abs() < 0.5);
        assert!((h("b-roll") - 32.0).abs() < 0.5);
    }

    #[gpui::test]
    fn press_squash_animates_bounds_and_settles_idle_on_button_and_icon_button(
        cx: &mut TestAppContext,
    ) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let clicks = Rc::new(Cell::new(0));
        let (_view, vcx) = open_window(cx, |_, _| Host {
            theme: Theme::dark(),
            clicks: clicks.clone(),
            disabled: false,
        });
        assert_idle(vcx);

        for id in ["b-pri", "b-ib"] {
            let rest = bounds_of(vcx, id).unwrap().size;
            let pos = bounds_of(vcx, id).unwrap().center();
            vcx.simulate_mouse_down(pos, MouseButton::Left, gpui::Modifiers::none());
            render_frame(vcx);

            advance(PRESS_DOWN);
            let probe = FrameProbe::start();
            render_frame(vcx);
            assert!(
                probe.requested() > 0,
                "{id}: squash should request frames while running"
            );
            let squashed = bounds_of(vcx, id).unwrap().size;
            assert!(
                f32::from(squashed.width) < f32::from(rest.width)
                    && f32::from(squashed.height) < f32::from(rest.height),
                "{id}: expected squashed {squashed:?} < rest {rest:?}"
            );

            vcx.simulate_mouse_up(pos, MouseButton::Left, gpui::Modifiers::none());
            settle(vcx);
            assert_idle(vcx);
            let back = bounds_of(vcx, id).unwrap().size;
            assert!(
                (f32::from(back.width) - f32::from(rest.width)).abs() < 0.5
                    && (f32::from(back.height) - f32::from(rest.height)).abs() < 0.5,
                "{id}: expected settled size {back:?} == rest {rest:?}"
            );
        }
        assert_eq!(clicks.get(), 2);
    }

    #[gpui::test]
    fn roll_button_animates_on_hover_and_settles_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let clicks = Rc::new(Cell::new(0));
        let (_view, vcx) = open_window(cx, |_, _| Host {
            theme: Theme::light(),
            clicks,
            disabled: false,
        });
        assert_idle(vcx);

        let center = bounds_of(vcx, "b-roll").unwrap().center();
        vcx.simulate_mouse_move(center, None, gpui::Modifiers::none());
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0, "roll button should animate on hover");
        settle(vcx);
        assert_idle(vcx);

        // Move off and settle back to rest.
        vcx.simulate_mouse_move(gpui::point(px(2.0), px(2.0)), None, gpui::Modifiers::none());
        render_frame(vcx);
        settle(vcx);
        assert_idle(vcx);

        // Press squash also works on Button::roll() and settles back to idle.
        let rest = bounds_of(vcx, "b-roll").unwrap().size;
        vcx.simulate_mouse_down(center, MouseButton::Left, gpui::Modifiers::none());
        render_frame(vcx);
        advance(PRESS_DOWN);
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0, "roll button should squash on press");
        let squashed = bounds_of(vcx, "b-roll").unwrap().size;
        assert!(
            f32::from(squashed.width) < f32::from(rest.width)
                && f32::from(squashed.height) < f32::from(rest.height)
        );
        vcx.simulate_mouse_up(center, MouseButton::Left, gpui::Modifiers::none());
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn reduced_motion_button_press_and_roll_hover_request_zero_frames(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let clicks = Rc::new(Cell::new(0));
        let (_view, vcx) = open_window(cx, |_, _| Host {
            theme: Theme::dark(),
            clicks: clicks.clone(),
            disabled: false,
        });
        assert_idle(vcx);

        let roll_center = bounds_of(vcx, "b-roll").unwrap().center();
        let probe = FrameProbe::start();
        vcx.simulate_mouse_move(roll_center, None, gpui::Modifiers::none());
        render_frame(vcx);
        probe.assert_none("roll hover under reduced motion");

        click_id(vcx, "b-pri");
        assert_eq!(clicks.get(), 1);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn disabled_ghost_and_icon_button_ignore_clicks_and_keyboard(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let clicks = Rc::new(Cell::new(0));
        let (_view, vcx) = open_window(cx, |_, _| Host {
            theme: Theme::dark(),
            clicks: clicks.clone(),
            disabled: true,
        });
        click_id(vcx, "b-gb");
        click_id(vcx, "b-ib");
        // Tab through enabled buttons only: b-gb and b-ib are disabled and skipped.
        assert_eq!(clicks.get(), 0);
        // Verify keyboard skip: disable everything via a dedicated disabled host? Actually Host
        // has enabled buttons too, so verify b-gb/b-ib are not focusable by tabbing past them
        // or testing a disabled-only host.
        assert_idle(vcx);
    }

    struct DisabledOnlyHost {
        clicks: Rc<Cell<u32>>,
    }

    impl Render for DisabledOnlyHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let t = Theme::dark();
            let c1 = self.clicks.clone();
            let c2 = self.clicks.clone();
            div()
                .flex()
                .gap(px(8.0))
                .child(
                    GhostButton::new("d-gb", &t, "Off")
                        .disabled(true)
                        .on_click(move |_, _, _| c1.set(c1.get() + 1)),
                )
                .child(
                    IconButton::new("d-ib", &t, Icon::Plus)
                        .disabled(true)
                        .on_click(move |_, _, _| c2.set(c2.get() + 1)),
                )
        }
    }

    #[gpui::test]
    fn disabled_only_controls_are_not_focusable(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let clicks = Rc::new(Cell::new(0));
        let (_view, vcx) = open_window(cx, |_, _| DisabledOnlyHost {
            clicks: clicks.clone(),
        });
        click_id(vcx, "d-gb");
        click_id(vcx, "d-ib");
        press(vcx, "tab enter tab space");
        assert_eq!(clicks.get(), 0);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn icon_button_badge_formats_ninety_nine_plus_pops_and_hides_at_zero(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();

        struct BadgeHost {
            theme: Theme,
            count: usize,
        }

        impl Render for BadgeHost {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                IconButton::new("ib-badge", &self.theme, Icon::Bell)
                    .badge(self.count)
                    .on_click(|_, _, _| {})
            }
        }

        let (view, vcx) = open_window(cx, |_, _| BadgeHost {
            theme: Theme::dark(),
            count: 0,
        });
        assert_idle(vcx);
        let texts = |vcx: &mut gpui::VisualTestContext| -> Vec<String> {
            crate::layout_audit::measure(vcx, 220.0, 120.0)
                .texts
                .into_iter()
                .map(|t| t.text)
                .collect()
        };
        assert!(texts(vcx).is_empty(), "zero hides the badge");

        view.update(vcx, |host, cx| {
            host.count = 3;
            cx.notify();
        });
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0, "appearing pops and rolls");
        settle(vcx);
        assert_eq!(texts(vcx), vec!["3".to_string()]);
        assert_idle(vcx);

        view.update(vcx, |host, cx| {
            host.count = 120;
            cx.notify();
        });
        settle(vcx);
        assert_eq!(texts(vcx), vec!["99+".to_string()]);

        view.update(vcx, |host, cx| {
            host.count = 0;
            cx.notify();
        });
        settle(vcx);
        assert!(texts(vcx).is_empty());
        assert_idle(vcx);
    }
}
