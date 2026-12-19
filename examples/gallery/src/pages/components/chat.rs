//! chat page: the web demo (`apps/playground/src/demos/chat/`) plus a live "Personalizar" panel.
//!
//! Parity follows `Vanilla.astro` and `React.tsx`: the same greeting, the four `ANSWERS`, the `VOICE`
//! status line under the box and the explanatory paragraph. The `chat-box` is `34rem` tall with the
//! `2xl` radius (`apps/playground/src/demos/demo.css:97`). Typing "borrar" drops the confirmation bar
//! with `Borrar` / `Cancelar` (`Vanilla.astro:87`).
//!
//! The panel drives, live, everything the new APIs expose: every [`ChatColors`] field, every
//! [`ChatMetrics`] field, the most-used [`ChatBackground`] options and the aura's palette and height.
//! Four chat-theme presets (`Web`, `Claro`, `Neón`, `Grafito`) and `Restablecer` sit on top; a test
//! checks every preset's ink reads at `>= 4.5:1` on its bubble.

use std::time::{Duration, Instant};

use gpui::{
    AnyElement, Context, Entity, FontWeight, Rgba, SharedString, Subscription, Window, div,
    prelude::*, px,
};
use mk_theme::{Theme, rgb};
use mk_ui::{
    Button, Chat, ChatBackground, ChatBackgroundPreset, ChatBackgroundVariant, ChatColors,
    ChatConfirmButton, ChatEvent, ChatMetrics, ChatRole, ColorField, ColorFormat, Select,
    SelectEvent, SelectOption, Slider, Toggle, VoiceAura, VoiceAuraColors, VoiceAuraState,
};

use crate::app::Gallery;
use crate::pages::P;

/// The demo's chat box height: `height: 34rem` (`apps/playground/src/demos/demo.css:97`) at the
/// default `16 px` root. The radius follows [`ChatMetrics::radius`] (web default `2xl` = `40 px`,
/// `components/chat/chat.css:4`), so the panel's radius slider changes the box live.
const BOX_HEIGHT: f32 = 544.0;

const ANSWERS: [&str; 4] = [
    "Hecho. Lo apunto para mañana a primera hora.",
    "Claro. Tienes tres tareas pendientes esta semana y una vence hoy.",
    "Listo, lo he movido a «Hecho».",
    "Puedo ayudarte con eso: ¿lo quieres como tarea o como nota?",
];

// ---------------------------------------------------------------------------------------------
// Chat-theme presets (gallery-only; the web demo has no such panel)
// ---------------------------------------------------------------------------------------------

/// A one-click chat look. `Custom` is the editable state: a base preset plus per-field overrides.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum ChatSkin {
    #[default]
    Web,
    Light,
    Neon,
    Graphite,
    Custom,
}

impl ChatSkin {
    const ALL: [Self; 5] = [
        Self::Web,
        Self::Light,
        Self::Neon,
        Self::Graphite,
        Self::Custom,
    ];

    fn index(self) -> usize {
        match self {
            Self::Web => 0,
            Self::Light => 1,
            Self::Neon => 2,
            Self::Graphite => 3,
            Self::Custom => 4,
        }
    }

    fn from_index(ix: usize) -> Self {
        Self::ALL[ix.min(Self::ALL.len() - 1)]
    }

    /// The [`ChatColors`] of a non-custom skin. `Custom` returns the web default (its overrides are
    /// applied by [`resolve_colors`]).
    fn colors(self, theme: &Theme) -> ChatColors {
        let web = ChatColors::themed(theme);
        match self {
            Self::Web | Self::Custom => web,
            Self::Light => web
                .user_bg(rgb(0x1D4ED8))
                .user_fg(rgb(0xFFFFFF))
                .assistant_bg(rgb(0xFFFFFF))
                .assistant_fg(rgb(0x1F2328))
                .system_fg(rgb(0x57606A))
                .composer_text(rgb(0x1F2328))
                .placeholder(rgb(0x6E7781))
                .action_bg(rgb(0xE7EDF5))
                .action_fg(rgb(0x1F2328))
                .action_hover_bg(rgb(0xD7E0EA))
                .recording_bg(rgb(0xCF222E))
                .focus_ring(rgb(0x005EEB))
                .thinking_glow(rgb(0xFFFFFF))
                .confirm_bg(rgb(0xF0F3F6))
                .confirm_fg(rgb(0x1F2328))
                .fade(rgb(0xF6F8FA)),
            Self::Neon => web
                .user_bg(rgb(0x00E5A8))
                .user_fg(rgb(0x03231A))
                .assistant_bg(rgb(0x0E1B2A))
                .assistant_fg(rgb(0xE6FFF6))
                .system_fg(rgb(0x7F9CA6))
                .composer_text(rgb(0xE6FFF6))
                .placeholder(rgb(0x6F8A94))
                .action_bg(rgb(0x00E5A8))
                .action_fg(rgb(0x03231A))
                .action_hover_bg(rgb(0x33EDBC))
                .recording_bg(rgb(0xFF3B6B))
                .focus_ring(rgb(0x00E5FF))
                .thinking_glow(rgb(0x00E5A8))
                .confirm_bg(rgb(0x0E1B2A))
                .confirm_fg(rgb(0xE6FFF6))
                .fade(rgb(0x05070D)),
            Self::Graphite => web
                .user_bg(rgb(0xE5E7EB))
                .user_fg(rgb(0x16181D))
                .assistant_bg(rgb(0x2A2E35))
                .assistant_fg(rgb(0xF2F4F7))
                .system_fg(rgb(0x9AA3AD))
                .composer_text(rgb(0xF2F4F7))
                .placeholder(rgb(0x8B949E))
                .action_bg(rgb(0x3A3F45))
                .action_fg(rgb(0xF2F4F7))
                .action_hover_bg(rgb(0x4A5057))
                .recording_bg(rgb(0xFF6B81))
                .focus_ring(rgb(0x8AB4FF))
                .thinking_glow(rgb(0xE5E7EB))
                .confirm_bg(rgb(0x2A2E35))
                .confirm_fg(rgb(0xF2F4F7))
                .fade(rgb(0x14161A)),
        }
    }

    /// The surface a translucent preset composites over. The web look (`Web`) uses the theme
    /// background; the fixed presets use their own stage.
    #[cfg(test)]
    fn backdrop(self, theme: &Theme) -> Rgba {
        match self {
            Self::Web | Self::Custom => theme.colors.bg,
            Self::Light => rgb(0xF6F8FA),
            Self::Neon => rgb(0x05070D),
            Self::Graphite => rgb(0x14161A),
        }
    }
}

const SKINS: [(&str, &str, &str); 5] = [
    ("web", "Web", "Web"),
    ("claro", "Claro", "Light"),
    ("neon", "Neón", "Neon"),
    ("grafito", "Grafito", "Graphite"),
    ("custom", "Personalizado", "Custom"),
];

/// The preset's ink on its bubble. `Custom` starts from `Web`, so it is the same test.
fn resolve_colors(
    skin: ChatSkin,
    custom_base: ChatSkin,
    overrides: &[Option<Rgba>; COLOR_FIELDS],
    theme: &Theme,
) -> ChatColors {
    let base = if skin == ChatSkin::Custom {
        custom_base
    } else {
        skin
    };
    let mut colors = base.colors(theme);
    if skin == ChatSkin::Custom {
        for (ix, color) in overrides.iter().enumerate() {
            if let Some(color) = color {
                colors = color_set(colors, ix, *color);
            }
        }
    }
    colors
}

// ---------------------------------------------------------------------------------------------
// The colour and metric tables behind the panel
// ---------------------------------------------------------------------------------------------

const COLOR_FIELDS: usize = 16;

const COLORS: [(&str, &str); COLOR_FIELDS] = [
    ("Fondo del usuario", "User fill"),
    ("Texto del usuario", "User ink"),
    ("Fondo del asistente", "Assistant fill"),
    ("Texto del asistente", "Assistant ink"),
    ("Texto del sistema", "System ink"),
    ("Texto del composer", "Composer text"),
    ("Placeholder", "Placeholder"),
    ("Fondo de los botones", "Button fill"),
    ("Icono de los botones", "Button ink"),
    ("Hover de los botones", "Button hover"),
    ("Grabación", "Recording"),
    ("Anillo de foco", "Focus ring"),
    ("Brillo de «Pensando…»", "Thinking glow"),
    ("Barra de confirmación", "Confirm bar"),
    ("Texto de confirmación", "Confirm ink"),
    ("Desvanecido inferior", "Bottom fade"),
];

fn color_value(c: &ChatColors, ix: usize) -> Rgba {
    match ix {
        0 => c.user_bg,
        1 => c.user_fg,
        2 => c.assistant_bg,
        3 => c.assistant_fg,
        4 => c.system_fg,
        5 => c.composer_text,
        6 => c.placeholder,
        7 => c.action_bg,
        8 => c.action_fg,
        9 => c.action_hover_bg,
        10 => c.recording_bg,
        11 => c.focus_ring,
        12 => c.thinking_glow,
        13 => c.confirm_bg,
        14 => c.confirm_fg,
        _ => c.fade,
    }
}

fn color_set(c: ChatColors, ix: usize, color: Rgba) -> ChatColors {
    match ix {
        0 => c.user_bg(color),
        1 => c.user_fg(color),
        2 => c.assistant_bg(color),
        3 => c.assistant_fg(color),
        4 => c.system_fg(color),
        5 => c.composer_text(color),
        6 => c.placeholder(color),
        7 => c.action_bg(color),
        8 => c.action_fg(color),
        9 => c.action_hover_bg(color),
        10 => c.recording_bg(color),
        11 => c.focus_ring(color),
        12 => c.thinking_glow(color),
        13 => c.confirm_bg(color),
        14 => c.confirm_fg(color),
        _ => c.fade(color),
    }
}

#[derive(Clone, Copy)]
enum MetricUnit {
    Px,
    Percent,
}

struct MetricDef {
    es: &'static str,
    en: &'static str,
    min: f32,
    max: f32,
    step: f32,
    unit: MetricUnit,
}

const METRICS: [MetricDef; 14] = [
    MetricDef {
        es: "Radio de la caja",
        en: "Box radius",
        min: 0.0,
        max: 64.0,
        step: 1.0,
        unit: MetricUnit::Px,
    },
    MetricDef {
        es: "Radio de burbuja",
        en: "Bubble radius",
        min: 0.0,
        max: 48.0,
        step: 1.0,
        unit: MetricUnit::Px,
    },
    MetricDef {
        es: "Padding horizontal",
        en: "Horizontal padding",
        min: 0.0,
        max: 40.0,
        step: 1.0,
        unit: MetricUnit::Px,
    },
    MetricDef {
        es: "Padding vertical",
        en: "Vertical padding",
        min: 0.0,
        max: 40.0,
        step: 1.0,
        unit: MetricUnit::Px,
    },
    MetricDef {
        es: "Tamaño de letra",
        en: "Font size",
        min: 10.0,
        max: 28.0,
        step: 1.0,
        unit: MetricUnit::Px,
    },
    MetricDef {
        es: "Interlineado",
        en: "Line height",
        min: 12.0,
        max: 36.0,
        step: 1.0,
        unit: MetricUnit::Px,
    },
    MetricDef {
        es: "Ancho máximo",
        en: "Max width",
        min: 0.3,
        max: 1.0,
        step: 0.05,
        unit: MetricUnit::Percent,
    },
    MetricDef {
        es: "Separación",
        en: "Gap",
        min: 0.0,
        max: 32.0,
        step: 1.0,
        unit: MetricUnit::Px,
    },
    MetricDef {
        es: "Margen interior",
        en: "Inner padding",
        min: 0.0,
        max: 40.0,
        step: 1.0,
        unit: MetricUnit::Px,
    },
    MetricDef {
        es: "Alto del desvanecido",
        en: "Fade height",
        min: 0.0,
        max: 120.0,
        step: 4.0,
        unit: MetricUnit::Px,
    },
    MetricDef {
        es: "Alto del composer",
        en: "Composer height",
        min: 40.0,
        max: 120.0,
        step: 2.0,
        unit: MetricUnit::Px,
    },
    MetricDef {
        es: "Letra del composer",
        en: "Composer font",
        min: 12.0,
        max: 36.0,
        step: 1.0,
        unit: MetricUnit::Px,
    },
    MetricDef {
        es: "Tamaño de botón",
        en: "Button size",
        min: 32.0,
        max: 96.0,
        step: 2.0,
        unit: MetricUnit::Px,
    },
    MetricDef {
        es: "Icono de botón",
        en: "Button icon",
        min: 12.0,
        max: 36.0,
        step: 2.0,
        unit: MetricUnit::Px,
    },
];

fn metric_value(m: &ChatMetrics, ix: usize) -> f32 {
    match ix {
        0 => m.radius,
        1 => m.bubble_radius,
        2 => m.bubble_pad_x,
        3 => m.bubble_pad_y,
        4 => m.bubble_font_size,
        5 => m.bubble_line_height,
        6 => m.bubble_max_width,
        7 => m.messages_gap,
        8 => m.messages_pad,
        9 => m.fade_height,
        10 => m.composer_min_height,
        11 => m.composer_font_size,
        12 => m.action_size,
        _ => m.action_icon_size,
    }
}

fn metric_set(m: &mut ChatMetrics, ix: usize, value: f32) {
    match ix {
        0 => m.radius = value,
        1 => m.bubble_radius = value,
        2 => m.bubble_pad_x = value,
        3 => m.bubble_pad_y = value,
        4 => m.bubble_font_size = value,
        5 => m.bubble_line_height = value,
        6 => m.bubble_max_width = value,
        7 => m.messages_gap = value,
        8 => m.messages_pad = value,
        9 => m.fade_height = value,
        10 => m.composer_min_height = value,
        11 => m.composer_font_size = value,
        12 => m.action_size = value,
        _ => m.action_icon_size = value,
    }
}

fn format_metric(value: f32, unit: MetricUnit) -> SharedString {
    match unit {
        MetricUnit::Px => format!("{value:.0} px").into(),
        MetricUnit::Percent => format!("{:.0}%", value * 100.0).into(),
    }
}

// ---------------------------------------------------------------------------------------------
// Background and aura option tables (same ones as the `chat-background` demo)
// ---------------------------------------------------------------------------------------------

const VARIANTS: [(&str, &str, &str); 6] = [
    ("blobs", "Manchas", "Blobs"),
    ("aurora", "Aurora", "Aurora"),
    ("mesh", "Malla", "Mesh"),
    ("dots", "Puntos", "Dots"),
    ("grid", "Cuadrícula", "Grid"),
    ("plain", "Superficie", "Plain"),
];

const PRESETS: [(&str, &str, &str); 6] = [
    ("none", "Ninguno", "None"),
    ("calm", "Calma", "Calm"),
    ("vivid", "Vivo", "Vivid"),
    ("night", "Noche", "Night"),
    ("paper", "Papel", "Paper"),
    ("studio", "Estudio", "Studio"),
];

const PALETTES: [(&str, &str, &str); 5] = [
    ("tema", "Del tema", "Theme"),
    ("atardecer", "Atardecer", "Sunset"),
    ("oceano", "Océano", "Ocean"),
    ("bosque", "Bosque", "Forest"),
    ("grafito", "Grafito", "Graphite"),
];

const AURA_PALETTES: [(&str, &str, &str); 2] = [
    ("tema", "Tema", "Theme"),
    ("espectro", "Espectro", "Spectrum"),
];

/// The four background colour slots (`--mk-chat-*` slots 1..4).
const BG_SLOTS: [(&str, &str); 4] = [
    ("Color 1", "Color 1"),
    ("Color 2", "Color 2"),
    ("Color 3", "Color 3"),
    ("Color 4", "Color 4"),
];

/// The variant each background preset picks (`PRESET_LOOK`, `chat-background/engine.ts:99-105`).
const PRESET_LOOK: [(usize, usize, f32); 6] = [
    (0, 2, 1.0),
    (0, 3, 0.55),
    (0, 4, 1.6),
    (1, 3, 0.7),
    (3, 2, 0.6),
    (4, 2, 0.5),
];

fn variant_of(ix: usize) -> ChatBackgroundVariant {
    ChatBackgroundVariant::ALL[ix.min(ChatBackgroundVariant::ALL.len() - 1)]
}

fn preset_of(ix: usize) -> Option<ChatBackgroundPreset> {
    match ix {
        1 => Some(ChatBackgroundPreset::Calm),
        2 => Some(ChatBackgroundPreset::Vivid),
        3 => Some(ChatBackgroundPreset::Night),
        4 => Some(ChatBackgroundPreset::Paper),
        5 => Some(ChatBackgroundPreset::Studio),
        _ => None,
    }
}

fn palette_colors(ix: usize) -> Option<Vec<Rgba>> {
    let hexes: &[u32] = match ix {
        1 => &[0xFF9A62, 0xE5527A, 0x7B4FD1],
        2 => &[0x2F7DE1, 0x27C1C9, 0x4B4FD6],
        3 => &[0x3FA56B, 0xB7D45A, 0x1F7A6E],
        4 => &[0x9AA0AA, 0x4B505A, 0xC9CCD2],
        _ => return None,
    };
    Some(hexes.iter().map(|h| rgb(*h)).collect())
}

fn options(
    table: &'static [(&'static str, &'static str, &'static str)],
    es: bool,
) -> Vec<SelectOption> {
    table
        .iter()
        .map(|(value, es_label, en_label)| {
            SelectOption::new(*value, if es { *es_label } else { *en_label })
        })
        .collect()
}

fn skin_options(es: bool) -> Vec<SelectOption> {
    options(&SKINS, es)
}

// ---------------------------------------------------------------------------------------------
// Page state
// ---------------------------------------------------------------------------------------------

struct ChatPageState {
    chat: Option<Entity<Chat>>,
    sub: Option<Subscription>,
    turn: usize,
    /// The assistant reading its answer aloud (`talk()` in the web demo).
    speech: Option<Speech>,
    /// The simulated microphone's envelope while it records.
    mic: Option<Speech>,

    skin: ChatSkin,
    custom_base: ChatSkin,
    custom_overrides: [Option<Rgba>; COLOR_FIELDS],
    metrics: ChatMetrics,

    bg_variant_ix: Option<usize>,
    bg_preset_ix: usize,
    bg_palette_ix: usize,
    bg_slots: [Option<Rgba>; 4],
    bg_grain: bool,
    bg_paused: bool,

    aura_palette_ix: usize,
    aura_height: f32,

    skin_select: Option<Entity<Select>>,
    bg_variant: Option<Entity<Select>>,
    bg_preset: Option<Entity<Select>>,
    bg_palette: Option<Entity<Select>>,
    aura_palette: Option<Entity<Select>>,

    last_theme: Option<Theme>,
    last_es: Option<bool>,
}

impl Default for ChatPageState {
    fn default() -> Self {
        Self {
            chat: None,
            sub: None,
            turn: 0,
            speech: None,
            mic: None,
            skin: ChatSkin::Web,
            custom_base: ChatSkin::Web,
            custom_overrides: [None; COLOR_FIELDS],
            metrics: ChatMetrics::default(),
            bg_variant_ix: None,
            bg_preset_ix: 0,
            bg_palette_ix: 0,
            bg_slots: [None; 4],
            bg_grain: true,
            bg_paused: false,
            aura_palette_ix: 1,
            aura_height: 0.48,
            skin_select: None,
            bg_variant: None,
            bg_preset: None,
            bg_palette: None,
            aura_palette: None,
            last_theme: None,
            last_es: None,
        }
    }
}

impl ChatPageState {
    /// The web demo's look again: theme colours, default metrics, blobs + spectrum aura at 48 %.
    fn reset_appearance(&mut self) {
        self.skin = ChatSkin::Web;
        self.custom_base = ChatSkin::Web;
        self.custom_overrides = [None; COLOR_FIELDS];
        self.metrics = ChatMetrics::default();
        self.bg_variant_ix = None;
        self.bg_preset_ix = 0;
        self.bg_palette_ix = 0;
        self.bg_slots = [None; 4];
        self.bg_grain = true;
        self.bg_paused = false;
        self.aura_palette_ix = 1;
        self.aura_height = 0.48;
    }
}

/// The demo's made-up speech envelope (`demos/voice-aura/speech.ts`): syllables of 110–280 ms
/// with a quick attack and a slower decay, short gaps inside a word, longer ones between words
/// and the odd breath. The web uses `Math.random`; a fixed-seed generator keeps it repeatable.
struct Speech {
    start: Instant,
    /// Seconds; `None` talks until stopped.
    duration: Option<f32>,
    /// `(at, length, peak)` in seconds.
    syllables: Vec<(f32, f32, f32)>,
}

impl Speech {
    fn new(duration: Option<f32>, seed: u32) -> Self {
        let mut state = seed.wrapping_mul(747_796_405).wrapping_add(2_891_336_453) | 1;
        let mut rand = move || {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            (state % 10_000) as f32 / 10_000.0
        };
        let end = duration.unwrap_or(600.0);
        let mut syllables = vec![(0.04, 0.16, 0.8)];
        loop {
            let (at, length, _) = syllables[syllables.len() - 1];
            let t = at + length;
            if t >= end {
                break;
            }
            let r = rand();
            let gap = if r < 0.1 {
                0.26 + rand() * 0.32
            } else if r < 0.38 {
                0.07 + rand() * 0.09
            } else {
                0.018 + rand() * 0.045
            };
            syllables.push((t + gap, 0.11 + rand() * 0.17, 0.42 + rand() * 0.58));
        }
        Self {
            start: Instant::now(),
            duration,
            syllables,
        }
    }

    fn ended(&self, now: Instant) -> bool {
        self.duration
            .is_some_and(|d| now.duration_since(self.start).as_secs_f32() >= d)
    }

    fn level(&self, now: Instant) -> f32 {
        let t = now.duration_since(self.start).as_secs_f32();
        let shape = self
            .syllables
            .iter()
            .find(|(at, length, _)| t >= *at && t <= at + length)
            .map_or(0.0, |(at, length, peak)| {
                let p = (t - at) / length;
                let s = if p < 0.22 {
                    p / 0.22
                } else {
                    (1.0 - (p - 0.22) / 0.78).powf(1.5)
                };
                peak * s
            });
        // The last 300 ms trail off.
        let tail = self
            .duration
            .map_or(1.0, |d| ((d - t) / 0.3).clamp(0.0, 1.0));
        (shape * tail).min(1.0)
    }
}

// ---------------------------------------------------------------------------------------------
// Small builder helpers
// ---------------------------------------------------------------------------------------------

fn label(p: &P, es: &'static str, en: &'static str) -> gpui::Div {
    div()
        .text_size(px(12.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(p.t.colors.muted)
        .whitespace_nowrap()
        .child(p.tr(es, en))
}

fn field(p: &P, es: &'static str, en: &'static str, el: impl IntoElement) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(label(p, es, en))
        .child(el)
        .into_any_element()
}

fn subhead(p: &P, es: &'static str, en: &'static str) -> gpui::Div {
    div()
        .text_size(px(13.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(p.t.colors.text)
        .whitespace_nowrap()
        .child(p.tr(es, en))
}

fn switch(
    p: &P,
    id: &'static str,
    es: &'static str,
    en: &'static str,
    on: bool,
    change: impl Fn(bool, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(Toggle::new(id, &p.t).on(on).on_change(change))
        .child(
            div()
                .text_size(px(13.0))
                .text_color(p.t.colors.text)
                .whitespace_nowrap()
                .child(p.tr(es, en)),
        )
        .into_any_element()
}

fn color_field(p: &P, ix: usize, colors: &ChatColors) -> AnyElement {
    let this = p.this.clone();
    div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(label(p, COLORS[ix].0, COLORS[ix].1))
        .child(
            ColorField::new(SharedString::from(format!("chat-color-{ix}")), &p.t)
                .color(color_value(colors, ix))
                .format(ColorFormat::Hex)
                .alpha(true)
                .width(190.0)
                .on_change(move |next, _, cx| {
                    this.update(cx, |g, cx| {
                        let st = g.state::<ChatPageState>();
                        if st.skin != ChatSkin::Custom {
                            st.custom_base = st.skin;
                            st.custom_overrides = [None; COLOR_FIELDS];
                        }
                        st.skin = ChatSkin::Custom;
                        st.custom_overrides[ix] = Some(next);
                        cx.notify();
                    });
                }),
        )
        .into_any_element()
}

fn bg_color_field(p: &P, ix: usize, color: Rgba) -> AnyElement {
    let this = p.this.clone();
    div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(label(p, BG_SLOTS[ix].0, BG_SLOTS[ix].1))
        .child(
            ColorField::new(SharedString::from(format!("chat-bg-color-{ix}")), &p.t)
                .color(color)
                .format(ColorFormat::Hex)
                .alpha(true)
                .width(190.0)
                .on_change(move |next, _, cx| {
                    this.update(cx, |g, cx| {
                        g.state::<ChatPageState>().bg_slots[ix] = Some(next);
                        cx.notify();
                    });
                }),
        )
        .into_any_element()
}

fn metric_slider(p: &P, ix: usize, value: f32) -> AnyElement {
    let def = &METRICS[ix];
    let this = p.this.clone();
    let unit = def.unit;
    let on_change = move |v: f32, _w: &mut Window, cx: &mut gpui::App| {
        this.update(cx, |g, cx| {
            metric_set(&mut g.state::<ChatPageState>().metrics, ix, v);
            cx.notify();
        });
    };
    div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(label(p, def.es, def.en))
        .child(
            Slider::new(SharedString::from(format!("chat-metric-{ix}")), &p.t)
                .range(def.min, def.max)
                .value(value)
                .step(def.step)
                .width(180.0)
                .format(move |v| format_metric(v, unit))
                .on_change(on_change),
        )
        .into_any_element()
}

fn ensure_select(
    slot: &mut Option<Entity<Select>>,
    id: &'static str,
    t: Theme,
    cx: &mut Context<Gallery>,
    options: Vec<SelectOption>,
    value: &'static str,
    on_change: impl Fn(&mut Gallery, usize, &mut Context<Gallery>) + 'static,
) -> Entity<Select> {
    slot.get_or_insert_with(|| {
        let select = cx.new(|cx| {
            Select::new(id, t, cx)
                .options(options)
                .with_value(value)
                .width(160.0)
        });
        cx.subscribe(&select, move |g, _s, ev: &SelectEvent, cx| {
            let SelectEvent::Changed(ix) = ev;
            on_change(g, *ix, cx);
        })
        .detach();
        select
    })
    .clone()
}

fn refresh_select(
    select: &Entity<Select>,
    options: Vec<SelectOption>,
    value: &str,
    t: Theme,
    cx: &mut Context<Gallery>,
) {
    select.update(cx, |s, cx| {
        s.set_theme(t, cx);
        s.set_options(options, cx);
        s.select_value(value, cx);
    });
}

// ---------------------------------------------------------------------------------------------
// The page
// ---------------------------------------------------------------------------------------------

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = p.t;
    let es = p.tr("es", "en") == "es";
    let placeholder = p.tr("Escribe un mensaje…", "Type a message…");
    let thinking = p.tr("Pensando…", "Thinking…");
    let welcome = p.tr(
        "Hola. Escríbeme algo para probar el chat.",
        "Hi. Type something to try the chat.",
    );

    // ---- the dropdowns (created once) ------------------------------------------------------
    let (skin_select, bg_variant, bg_preset, bg_palette, aura_palette) = {
        let st = g.state::<ChatPageState>();
        let skin_ix = st.skin.index();
        let shown_variant = st.bg_variant_ix.unwrap_or(PRESET_LOOK[st.bg_preset_ix].0);
        let variant_value = VARIANTS[shown_variant].0;
        let preset_value = PRESETS[st.bg_preset_ix].0;
        let palette_value = PALETTES[st.bg_palette_ix].0;
        let aura_value = AURA_PALETTES[st.aura_palette_ix].0;
        let skin_select = ensure_select(
            &mut st.skin_select,
            "chat-skin",
            t,
            cx,
            skin_options(es),
            SKINS[skin_ix].0,
            |g, ix, cx| {
                let skin = ChatSkin::from_index(ix);
                let st = g.state::<ChatPageState>();
                if skin == ChatSkin::Custom {
                    if st.skin != ChatSkin::Custom {
                        st.custom_base = st.skin;
                    }
                } else {
                    st.custom_base = skin;
                    st.custom_overrides = [None; COLOR_FIELDS];
                }
                st.skin = skin;
                cx.notify();
            },
        );
        let bg_variant = ensure_select(
            &mut st.bg_variant,
            "chat-bg-variant",
            t,
            cx,
            options(&VARIANTS, es),
            variant_value,
            |g, ix, cx| {
                g.state::<ChatPageState>().bg_variant_ix = Some(ix);
                cx.notify();
            },
        );
        let bg_preset = ensure_select(
            &mut st.bg_preset,
            "chat-bg-preset",
            t,
            cx,
            options(&PRESETS, es),
            preset_value,
            |g, ix, cx| {
                let st = g.state::<ChatPageState>();
                st.bg_preset_ix = ix;
                st.bg_variant_ix = None;
                st.bg_slots = [None; 4];
                cx.notify();
            },
        );
        let bg_palette = ensure_select(
            &mut st.bg_palette,
            "chat-bg-palette",
            t,
            cx,
            options(&PALETTES, es),
            palette_value,
            |g, ix, cx| {
                let st = g.state::<ChatPageState>();
                st.bg_palette_ix = ix;
                st.bg_slots = [None; 4];
                cx.notify();
            },
        );
        let aura_palette = ensure_select(
            &mut st.aura_palette,
            "chat-aura-palette",
            t,
            cx,
            options(&AURA_PALETTES, es),
            aura_value,
            |g, ix, cx| {
                g.state::<ChatPageState>().aura_palette_ix = ix;
                cx.notify();
            },
        );
        (skin_select, bg_variant, bg_preset, bg_palette, aura_palette)
    };

    // ---- current appearance ----------------------------------------------------------------
    let (
        skin,
        custom_base,
        custom_overrides,
        metrics,
        bg_variant_ix,
        bg_preset_ix,
        bg_palette_ix,
        bg_slots,
        bg_grain,
        bg_paused,
        aura_palette_ix,
        aura_height,
        last_theme,
        last_es,
    ) = {
        let st = g.state::<ChatPageState>();
        (
            st.skin,
            st.custom_base,
            st.custom_overrides,
            st.metrics,
            st.bg_variant_ix,
            st.bg_preset_ix,
            st.bg_palette_ix,
            st.bg_slots,
            st.bg_grain,
            st.bg_paused,
            st.aura_palette_ix,
            st.aura_height,
            st.last_theme,
            st.last_es,
        )
    };
    let colors = resolve_colors(skin, custom_base, &custom_overrides, &t);
    let shown_variant_ix = bg_variant_ix.unwrap_or(PRESET_LOOK[bg_preset_ix].0);

    // ---- the chat (created once) ------------------------------------------------------------
    let existing_chat = g.state::<ChatPageState>().chat.clone();
    let chat = match existing_chat {
        Some(chat) => chat,
        None => {
            let chat = cx.new(|cx| {
                let mut chat = Chat::new("chat-demo", t, cx)
                    .placeholder(placeholder)
                    .thinking_label(thinking)
                    .mic(true)
                    // The live background reaches the bottom edge; an opaque fade band would hide it.
                    .fade(false);
                // History stays still (`animateExisting` off on the web).
                chat.add_history([(ChatRole::Assistant, welcome.into())], false, cx);
                chat
            });
            let sub = cx.subscribe(&chat, |g: &mut Gallery, chat, event: &ChatEvent, cx| {
                match event {
                    ChatEvent::Send { text } => {
                        let text = text.clone();
                        let answer = {
                            let state = g.state::<ChatPageState>();
                            let answer = ANSWERS[state.turn % ANSWERS.len()];
                            state.turn += 1;
                            answer
                        };
                        let wants_confirm = text.to_lowercase().contains("borrar");
                        g.state::<ChatPageState>().speech = None;
                        chat.update(cx, |chat, cx| {
                            chat.add(ChatRole::User, text, cx);
                            chat.pending(cx);
                        });
                        // A simulated answer between 0.2 and 1.6 s: a fast one never shows the
                        // placeholder, a slow one morphs it into the reply.
                        let wait = 200 + (answer.len() as u64 * 97) % 1400;
                        cx.notify();
                        cx.spawn(async move |this, cx| {
                            cx.background_executor()
                                .timer(Duration::from_millis(wait))
                                .await;
                            let _ = chat.update(cx, |chat, cx| {
                                chat.reply(answer, cx);
                                if wants_confirm {
                                    chat.confirm(
                                        "¿Borro la tarea seleccionada?",
                                        vec![
                                            ChatConfirmButton::primary("Borrar"),
                                            ChatConfirmButton::text("Cancelar"),
                                        ],
                                        cx,
                                    );
                                }
                            });
                            // The assistant reads the answer: about 15 characters a second.
                            let _ = this.update(cx, |g, cx| {
                                let seconds =
                                    (0.9 + answer.chars().count() as f32 * 0.062).min(9.0);
                                g.state::<ChatPageState>().speech =
                                    Some(Speech::new(Some(seconds), answer.len() as u32));
                                cx.notify();
                            });
                        })
                        .detach();
                    }
                    ChatEvent::Mic => {
                        let on = !chat.read(cx).is_recording();
                        chat.update(cx, |chat, cx| chat.set_recording(on, cx));
                        g.state::<ChatPageState>().mic = on.then(|| Speech::new(None, 7));
                        cx.notify();
                    }
                    ChatEvent::Confirm { .. } => cx.notify(),
                }
            });
            let st = g.state::<ChatPageState>();
            st.chat = Some(chat.clone());
            st.sub = Some(sub);
            chat
        }
    };

    // ---- live appearance into the chat -------------------------------------------------------
    chat.update(cx, |chat, cx| {
        chat.set_theme(t, cx);
        chat.set_colors(colors, cx);
        chat.set_metrics(metrics, cx);
    });

    let pending = chat.read(cx).is_pending();
    let recording = chat.read(cx).is_recording();
    let now = Instant::now();
    let (speaking, heard) = {
        let state = g.state::<ChatPageState>();
        if state.speech.as_ref().is_some_and(|s| s.ended(now)) {
            state.speech = None;
        }
        (
            state.speech.as_ref().map(|s| s.level(now)),
            state.mic.as_ref().map_or(0.0, |s| s.level(now)),
        )
    };
    // At rest with the microphone on, the aura listens; otherwise the assistant's state shows.
    let (voice, level) = if pending {
        (VoiceAuraState::Thinking, 0.0)
    } else if let Some(level) = speaking {
        (VoiceAuraState::Speaking, level)
    } else if recording {
        (VoiceAuraState::Listening, heard)
    } else {
        (VoiceAuraState::Idle, 0.0)
    };
    // Exact web `VOICE` lines (`React.tsx:14-19`, `Vanilla.astro:23-28`).
    let status = match voice {
        VoiceAuraState::Idle => p.tr("Aura en espera", "Aura at rest"),
        VoiceAuraState::Listening => p.tr(
            "Micrófono activo: el aura sigue tu voz",
            "Microphone on: the aura follows your voice",
        ),
        VoiceAuraState::Thinking => p.tr("El asistente está pensando", "The assistant is thinking"),
        VoiceAuraState::Speaking => p.tr(
            "El asistente está respondiendo",
            "The assistant is answering",
        ),
    };

    // ---- keep the dropdowns in sync with theme, language and presets ------------------------
    if last_theme != Some(t) || last_es != Some(es) {
        refresh_select(&skin_select, skin_options(es), SKINS[skin.index()].0, t, cx);
        refresh_select(
            &bg_variant,
            options(&VARIANTS, es),
            VARIANTS[shown_variant_ix].0,
            t,
            cx,
        );
        refresh_select(
            &bg_preset,
            options(&PRESETS, es),
            PRESETS[bg_preset_ix].0,
            t,
            cx,
        );
        refresh_select(
            &bg_palette,
            options(&PALETTES, es),
            PALETTES[bg_palette_ix].0,
            t,
            cx,
        );
        refresh_select(
            &aura_palette,
            options(&AURA_PALETTES, es),
            AURA_PALETTES[aura_palette_ix].0,
            t,
            cx,
        );
        let st = g.state::<ChatPageState>();
        st.last_theme = Some(t);
        st.last_es = Some(es);
    } else {
        skin_select.update(cx, |s, cx| s.select_value(SKINS[skin.index()].0, cx));
        bg_variant.update(cx, |s, cx| s.select_value(VARIANTS[shown_variant_ix].0, cx));
        bg_preset.update(cx, |s, cx| s.select_value(PRESETS[bg_preset_ix].0, cx));
        bg_palette.update(cx, |s, cx| s.select_value(PALETTES[bg_palette_ix].0, cx));
        aura_palette.update(cx, |s, cx| {
            s.select_value(AURA_PALETTES[aura_palette_ix].0, cx)
        });
    }

    // ---- background and aura ----------------------------------------------------------------
    let mut bg = ChatBackground::new("chat-demo-background", &t)
        .variant(variant_of(shown_variant_ix))
        .energy(heard)
        .grain(bg_grain)
        .animate(!bg_paused);
    if let Some(preset) = preset_of(bg_preset_ix) {
        bg = bg.preset(preset);
    }
    if let Some(palette) = palette_colors(bg_palette_ix) {
        bg = bg.colors(palette);
    }
    for (ix, slot) in bg_slots.iter().enumerate() {
        if let Some(color) = slot {
            bg = bg.color(ix + 1, *color);
        }
    }
    let resolved_bg_colors = bg.resolved().colors;

    let spectrum = VoiceAuraColors::new(rgb(0x3987E5), rgb(0x9085E9), rgb(0xE87BA4));
    let mut aura = VoiceAura::new("chat-demo-aura", &t)
        .state(voice)
        .level(level)
        .height(aura_height);
    if aura_palette_ix == 1 {
        aura = aura.colors(spectrum);
    }

    let radius = metrics.radius.clamp(0.0, 64.0);
    // No `w_full`: the column stretches the box. A percentage width resolved against the
    // column's intrinsic pass and collapsed the box to its content (~470 px).
    let boxed = div()
        .debug_selector(|| "chat-demo-box".into())
        .relative()
        .h(px(BOX_HEIGHT))
        .rounded(px(radius))
        .bg(t.colors.bg)
        .border_1()
        .border_color(t.colors.outline_soft)
        .overflow_hidden()
        .child(bg)
        .child(aura)
        .child(chat);

    // ---- the "Personalizar" panel ------------------------------------------------------------
    let reset = {
        let this = p.this.clone();
        move |_: &gpui::ClickEvent, _w: &mut Window, cx: &mut gpui::App| {
            this.update(cx, |g, cx| {
                g.state::<ChatPageState>().reset_appearance();
                cx.notify();
            });
        }
    };
    let set_grain = {
        let this = p.this.clone();
        move |on: bool, _w: &mut Window, cx: &mut gpui::App| {
            this.update(cx, |g, cx| {
                g.state::<ChatPageState>().bg_grain = on;
                cx.notify();
            });
        }
    };
    let set_paused = {
        let this = p.this.clone();
        move |on: bool, _w: &mut Window, cx: &mut gpui::App| {
            this.update(cx, |g, cx| {
                g.state::<ChatPageState>().bg_paused = on;
                cx.notify();
            });
        }
    };
    let set_height = {
        let this = p.this.clone();
        move |v: f32, _w: &mut Window, cx: &mut gpui::App| {
            this.update(cx, |g, cx| {
                g.state::<ChatPageState>().aura_height = v;
                cx.notify();
            });
        }
    };

    let colors_grid = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_start()
        .gap(px(14.0))
        .children((0..COLOR_FIELDS).map(|ix| color_field(p, ix, &colors)));
    let metrics_grid = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_start()
        .gap(px(14.0))
        .children((0..METRICS.len()).map(|ix| metric_slider(p, ix, metric_value(&metrics, ix))));
    let bg_slots_grid = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_start()
        .gap(px(14.0))
        .children((0..4).map(|ix| bg_color_field(p, ix, resolved_bg_colors[ix])));

    let panel = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(22.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(subhead(p, "Tema del chat", "Chat theme"))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_end()
                        .gap(px(14.0))
                        .child(field(p, "Preset", "Preset", skin_select))
                        .child(
                            Button::secondary("chat-reset", &t, p.tr("Restablecer", "Reset"))
                                .on_click(reset),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(subhead(p, "Colores", "Colours"))
                .child(colors_grid),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(subhead(p, "Medidas", "Measurements"))
                .child(metrics_grid),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(subhead(p, "Fondo", "Background"))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_end()
                        .gap(px(14.0))
                        .child(field(p, "Variante", "Variant", bg_variant))
                        .child(field(p, "Preset", "Preset", bg_preset))
                        .child(field(p, "Paleta", "Palette", bg_palette)),
                )
                .child(bg_slots_grid)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap(px(16.0))
                        .child(switch(
                            p,
                            "chat-bg-grain",
                            "Grano",
                            "Grain",
                            bg_grain,
                            set_grain,
                        ))
                        .child(switch(
                            p,
                            "chat-bg-paused",
                            "Pausa",
                            "Pause",
                            bg_paused,
                            set_paused,
                        )),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(subhead(p, "Aura", "Aura"))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_end()
                        .gap(px(14.0))
                        .child(field(p, "Paleta", "Palette", aura_palette))
                        .child(field(
                            p,
                            "Altura",
                            "Height",
                            Slider::new("chat-aura-height", &t)
                                .range(0.2, 0.9)
                                .value(aura_height)
                                .step(0.01)
                                .width(200.0)
                                .format(|v| format!("{:.0}%", v * 100.0).into())
                                .on_change(set_height),
                        )),
                ),
        );

    // ---- snippets --------------------------------------------------------------------------
    let recipes = div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(p.code_block("chat-metrics"))
        .child(p.code_block("chat-full"));

    let demo = div()
        .debug_selector(|| "chat-demo-column".into())
        .w_full()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(boxed)
        .child(p.caption(status))
        .child(p.caption(p.tr(
            "Respuestas simuladas entre 0.2 y 1.6 s: si tardan más de 500 ms aparece «Pensando…» y se transforma en la respuesta. Mientras piensa, el aura brilla despacio; cuando responde, sube con su voz simulada; con el micrófono, sigue tu voz. Escribe «borrar» para ver la barra de confirmación.",
            "Simulated answers take 0.2-1.6 s: past 500 ms \"Thinking…\" appears and morphs into the reply. While it thinks the aura glows slowly; when it answers it rises with its simulated voice; with the microphone on, it follows your voice. Type \"borrar\" to see the confirmation bar.",
        )));

    p.section_page(
        p.tr(
            "Chat controlado por la app: burbujas de cristal, desvanecido de 64 px y un composer de 64 px que crece con el texto. La app guarda los mensajes y contesta con add / pending / reply. El panel cambia en vivo colores, medidas, fondo y aura.",
            "App-controlled chat: glass bubbles, a 64 px bottom fade and a 64 px composer that grows with its text. The app keeps the messages and answers with add / pending / reply. The panel changes colours, measurements, background and aura live.",
        ),
        vec![
            p.example(
                p.tr("Conversación en vivo", "Live conversation"),
                Some(p.tr(
                    "La burbuja crece desde su lado (escala 0,5 → 1, 0,7 s, curva firma) y sus palabras suben (16 px, 0,25 s, back.out). Enter envía; Shift+Enter salta de línea.",
                    "The bubble grows from its side (scale 0.5 → 1, 0.7 s, signature curve) and its words rise (16 px, 0.25 s, back.out). Enter sends; Shift+Enter adds a line.",
                )),
                demo,
                Some("chat"),
            ),
            p.example(
                p.tr("Personalizar", "Customise"),
                Some(p.tr(
                    "Todo lo que exponen ChatColors y ChatMetrics, más variante, preset, paleta y colores 1–4 del fondo y la paleta/altura del aura. Los presets de tema leen con contraste ≥ 4,5:1.",
                    "Everything ChatColors and ChatMetrics expose, plus the background's variant, preset, palette and colors 1–4 and the aura's palette/height. The theme presets read at ≥ 4.5:1 contrast.",
                )),
                panel,
                Some("chat-colors"),
            ),
            p.example(p.tr("Recetas", "Recipes"), None, recipes, None),
        ],
    )
}

#[cfg(test)]
mod tests {
    use mk_ui::{composite_over, contrast_ratio};

    use super::*;

    /// The WCAG threshold for body text: every preset's bubble ink must reach it on its bubble,
    /// composited over the surface the preset is meant to sit on (the web `Web` look is
    /// translucent, so it must be flattened first).
    #[test]
    fn every_chat_skin_reads_at_least_4_5_to_1() {
        for theme in [Theme::dark(), Theme::light(), Theme::oled()] {
            for skin in ChatSkin::ALL {
                if skin == ChatSkin::Custom {
                    continue;
                }
                let colors = skin.colors(&theme);
                let backdrop = skin.backdrop(&theme);
                for (who, bg, fg) in [
                    ("user", colors.user_bg, colors.user_fg),
                    ("assistant", colors.assistant_bg, colors.assistant_fg),
                ] {
                    let bubble = composite_over(bg, backdrop);
                    let ink = composite_over(fg, bubble);
                    let ratio = contrast_ratio(ink, bubble);
                    assert!(ratio >= 4.5, "{skin:?} {who} on {theme:?}: {ratio:.2}:1",);
                }
            }
        }
    }

    /// Every table row of the panel points at a real field and back (no copy/paste drift).
    #[test]
    fn color_and_metric_tables_round_trip() {
        let base = ChatColors::themed(&Theme::dark());
        let probe = rgb(0x123456);
        for ix in 0..COLOR_FIELDS {
            let changed = color_set(base, ix, probe);
            assert_eq!(color_value(&changed, ix), probe, "colour {ix}");
            let restored = color_set(changed, ix, color_value(&base, ix));
            assert_eq!(
                color_value(&restored, ix),
                color_value(&base, ix),
                "colour {ix}"
            );
        }
        let mut metrics = ChatMetrics::default();
        for ix in 0..METRICS.len() {
            let value = metric_value(&metrics, ix);
            metric_set(&mut metrics, ix, value);
            assert_eq!(metric_value(&metrics, ix), value, "metric {ix}");
        }
    }
}
