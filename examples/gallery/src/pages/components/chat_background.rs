//! chat-background page: the web demo (`apps/playground/src/demos/chat-background/`: `React.tsx`,
//! `Vanilla.astro`, `demo.css`, `palettes.ts`, `customize.ts`) plus the "Personalizar" panel with
//! every option of the component's API live.

use std::time::Duration;

use gpui::{
    AnyElement, Context, Entity, FontWeight, Rgba, SharedString, Window, div, prelude::*, px,
};
use mk_theme::{Theme, rgb};
use mk_ui::{
    Button, ButtonSize, ChatBackground, ChatBackgroundPreset, ChatBackgroundVariant, ColorField,
    Icon, Select, SelectEvent, SelectOption, Slider, TextField, TextFieldEvent, Toggle,
    parse_color,
};

use crate::app::Gallery;
use crate::pages::{P, customize};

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

/// Layers each variant starts with (`VARIANT_COUNT`, `palettes.ts:47`).
const VARIANT_COUNT: [usize; 6] = [2, 3, 4, 2, 2, 1];

/// What each preset sets, only so the quick controls can show it (`PRESET_LOOK`,
/// `palettes.ts:37-44`).
const PRESET_LOOK: [(usize, usize, f32); 6] = [
    (0, 2, 1.0),
    (0, 3, 0.55),
    (0, 4, 1.6),
    (1, 3, 0.7),
    (3, 2, 0.6),
    (4, 2, 0.5),
];

/// One value changed by the "Personalizar" panel; `None` keeps the demo's own value (the web
/// panel only publishes the props the user touched, `customize-panel.ts:6-12`).
#[derive(Clone, Debug, Default, PartialEq)]
struct Custom {
    variant: Option<usize>,
    preset: Option<usize>,
    energy: Option<f32>,
    blobs: Option<usize>,
    size: Option<f32>,
    blur: Option<f32>,
    intensity: Option<f32>,
    speed: Option<f32>,
    grain: Option<bool>,
    grain_strength: Option<f32>,
    interactive: Option<bool>,
    paused: Option<bool>,
    colors: Option<Vec<Rgba>>,
    slots: [Option<Rgba>; 4],
    background: Option<Rgba>,
    saturate: Option<f32>,
    lean: Option<f32>,
    pattern_gap: Option<f32>,
    opacity: Option<f32>,
    pattern_size: Option<f32>,
    pattern_color: Option<Rgba>,
    surface: Option<Rgba>,
    fade_ms: Option<f32>,
    change_ms: Option<f32>,
}

impl Custom {
    fn any(&self) -> bool {
        *self != Custom::default()
    }
}

struct State {
    quick_variant: Option<Entity<Select>>,
    quick_preset: Option<Entity<Select>>,
    palette: Option<Entity<Select>>,
    panel_variant: Option<Entity<Select>>,
    panel_preset: Option<Entity<Select>>,
    colors_text: Option<Entity<TextField>>,
    last_theme: Option<Theme>,
    last_es: Option<bool>,
    /// `None` = the preset (or the default) decides, like the web demo's `null` state.
    variant_ix: Option<usize>,
    preset_ix: usize,
    palette_ix: usize,
    blobs: Option<usize>,
    speed: Option<f32>,
    blur: Option<f32>,
    grain: bool,
    interactive: bool,
    paused: bool,
    energy: f32,
    busy: bool,
    custom: Custom,
}

impl Default for State {
    fn default() -> Self {
        Self {
            quick_variant: None,
            quick_preset: None,
            palette: None,
            panel_variant: None,
            panel_preset: None,
            colors_text: None,
            last_theme: None,
            last_es: None,
            variant_ix: None,
            preset_ix: 0,
            palette_ix: 0,
            blobs: None,
            speed: None,
            blur: None,
            grain: true,
            interactive: false,
            paused: false,
            energy: 0.0,
            busy: false,
            custom: Custom::default(),
        }
    }
}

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

/// The demo's palettes (`palettes.ts:2-8`); `0` leaves the colours to the theme.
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

/// The panel's selects show the raw prop values (`customize.ts` lists `blobs`, `aurora`, ...).
fn raw_options(table: &'static [(&'static str, &'static str, &'static str)]) -> Vec<SelectOption> {
    table
        .iter()
        .map(|(value, _, _)| SelectOption::new(*value, *value))
        .collect()
}

fn quick_preset(st: &mut State, ix: usize) {
    st.preset_ix = ix;
    st.variant_ix = None;
    st.blobs = None;
    st.speed = None;
    st.blur = None;
}

struct SelectSpec {
    id: &'static str,
    options: Vec<SelectOption>,
    value: &'static str,
    width: f32,
    apply: fn(&mut State, usize),
}

fn select_entity(
    slot: &mut Option<Entity<Select>>,
    theme: Theme,
    cx: &mut Context<Gallery>,
    spec: SelectSpec,
) -> Entity<Select> {
    slot.get_or_insert_with(|| {
        let select = cx.new(|cx| {
            Select::new(spec.id, theme, cx)
                .options(spec.options)
                .with_value(spec.value)
                .width(spec.width)
        });
        cx.subscribe(&select, move |g, _select, ev: &SelectEvent, cx| {
            let SelectEvent::Changed(ix) = ev;
            (spec.apply)(g.state::<State>(), *ix);
            cx.notify();
        })
        .detach();
        select
    })
    .clone()
}

fn ensure_colors_text(
    slot: &mut Option<Entity<TextField>>,
    theme: Theme,
    cx: &mut Context<Gallery>,
) -> Entity<TextField> {
    slot.get_or_insert_with(|| {
        let field = cx.new(|cx| {
            TextField::new(theme, cx)
                .placeholder("#6750a4, rgb(255 180 169)")
                .with_text("")
        });
        cx.subscribe(&field, |g, field, ev: &TextFieldEvent, cx| {
            if *ev != TextFieldEvent::Changed {
                return;
            }
            let text = field.read(cx).text().to_string();
            apply_colors_text(g, &text, &field, cx);
        })
        .detach();
        field
    })
    .clone()
}

fn apply_colors_text(
    g: &mut Gallery,
    text: &str,
    field: &Entity<TextField>,
    cx: &mut Context<Gallery>,
) {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        g.state::<State>().custom.colors = None;
        field.update(cx, |f, cx| f.set_error(None::<SharedString>, cx));
        cx.notify();
        return;
    }
    let mut parsed = Vec::new();
    let mut ok = true;
    for part in trimmed.split(',') {
        match parse_color(part.trim()) {
            Some(color) => parsed.push(color),
            None => {
                ok = false;
                break;
            }
        }
    }
    if ok && !parsed.is_empty() {
        g.state::<State>().custom.colors = Some(parsed);
        field.update(cx, |f, cx| f.set_error(None::<SharedString>, cx));
    } else {
        field.update(cx, |f, cx| {
            f.set_error(Some(SharedString::from("#rrggbb, rgb(…)")), cx)
        });
    }
    cx.notify();
}

fn state_slider(
    this: &Entity<Gallery>,
    f: impl Fn(&mut State, f32) + 'static,
) -> impl Fn(f32, &mut Window, &mut gpui::App) + 'static {
    let this = this.clone();
    move |value, _, cx| {
        this.update(cx, |g, cx| {
            f(g.state::<State>(), value);
            cx.notify();
        });
    }
}

fn state_toggle(
    this: &Entity<Gallery>,
    f: impl Fn(&mut State, bool) + 'static,
) -> impl Fn(bool, &mut Window, &mut gpui::App) + 'static {
    let this = this.clone();
    move |on, _, cx| {
        this.update(cx, |g, cx| {
            f(g.state::<State>(), on);
            cx.notify();
        });
    }
}

fn custom_slider(
    this: &Entity<Gallery>,
    f: impl Fn(&mut Custom, f32) + 'static,
) -> impl Fn(f32, &mut Window, &mut gpui::App) + 'static {
    let this = this.clone();
    move |value, _, cx| {
        this.update(cx, |g, cx| {
            f(&mut g.state::<State>().custom, value);
            cx.notify();
        });
    }
}

fn custom_toggle(
    this: &Entity<Gallery>,
    f: impl Fn(&mut Custom, bool) + 'static,
) -> impl Fn(bool, &mut Window, &mut gpui::App) + 'static {
    let this = this.clone();
    move |on, _, cx| {
        this.update(cx, |g, cx| {
            f(&mut g.state::<State>().custom, on);
            cx.notify();
        });
    }
}

fn custom_color(
    this: &Entity<Gallery>,
    f: impl Fn(&mut Custom, Rgba) + 'static,
) -> impl Fn(Rgba, &mut Window, &mut gpui::App) + 'static {
    let this = this.clone();
    move |color, _, cx| {
        this.update(cx, |g, cx| {
            f(&mut g.state::<State>().custom, color);
            cx.notify();
        });
    }
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = p.t;
    let c = t.colors;
    let roles = t.m3_roles();
    let es = p.tr("es", "en") == "es";

    // ---- the five dropdowns and the "colors" text field, created once ---------------------
    let panel_select_w = customize::control_width(p).clamp(140.0, 286.0);
    let (quick_variant, quick_preset, palette, panel_variant, panel_preset) = {
        let st = g.state::<State>();
        let qv = select_entity(
            &mut st.quick_variant,
            t,
            cx,
            SelectSpec {
                id: "cbg-quick-variant",
                options: options(&VARIANTS, es),
                value: "blobs",
                width: 260.0,
                apply: |st, ix| st.variant_ix = Some(ix),
            },
        );
        let qp = select_entity(
            &mut st.quick_preset,
            t,
            cx,
            SelectSpec {
                id: "cbg-quick-preset",
                options: options(&PRESETS, es),
                value: "none",
                width: 260.0,
                apply: quick_preset,
            },
        );
        let pal = select_entity(
            &mut st.palette,
            t,
            cx,
            SelectSpec {
                id: "cbg-palette",
                options: options(&PALETTES, es),
                value: "tema",
                width: 260.0,
                apply: |st, ix| st.palette_ix = ix,
            },
        );
        let pv = select_entity(
            &mut st.panel_variant,
            t,
            cx,
            SelectSpec {
                id: "cbg-panel-variant",
                options: raw_options(&VARIANTS),
                value: "blobs",
                width: panel_select_w,
                apply: |st, ix| st.custom.variant = Some(ix),
            },
        );
        let pp = select_entity(
            &mut st.panel_preset,
            t,
            cx,
            SelectSpec {
                id: "cbg-panel-preset",
                options: raw_options(&PRESETS),
                value: "none",
                width: panel_select_w,
                apply: |st, ix| st.custom.preset = Some(ix),
            },
        );
        (qv, qp, pal, pv, pp)
    };
    let colors_text = ensure_colors_text(&mut g.state::<State>().colors_text, t, cx);

    // ---- snapshot ---------------------------------------------------------------------------
    let (
        variant_ix,
        preset_ix,
        palette_ix,
        blobs,
        speed,
        blur,
        grain,
        interactive,
        paused,
        energy,
        busy,
        custom,
    ) = {
        let st = g.state::<State>();
        (
            st.variant_ix,
            st.preset_ix,
            st.palette_ix,
            st.blobs,
            st.speed,
            st.blur,
            st.grain,
            st.interactive,
            st.paused,
            st.energy,
            st.busy,
            st.custom.clone(),
        )
    };
    let last_theme = g.state::<State>().last_theme;
    let last_es = g.state::<State>().last_es;

    let resolved_preset_ix = custom.preset.unwrap_or(preset_ix);
    let look = PRESET_LOOK[resolved_preset_ix.min(PRESET_LOOK.len() - 1)];
    let shown_variant_ix = custom.variant.or(variant_ix).unwrap_or(look.0);
    let shown_blobs = custom.blobs.or(blobs).unwrap_or_else(|| {
        if variant_ix.is_none() && resolved_preset_ix > 0 {
            look.1
        } else {
            VARIANT_COUNT[shown_variant_ix.min(VARIANT_COUNT.len() - 1)]
        }
    });
    let shown_speed = custom.speed.or(speed).unwrap_or(look.2);
    let shown_blur = custom.blur.or(blur).unwrap_or(1.0);
    let panel_variant_ix = custom.variant.unwrap_or(0);
    let panel_preset_ix = custom.preset.unwrap_or(0);

    // ---- keep the dropdowns in sync with the theme, the language and the preset look -------
    if last_theme != Some(t) || last_es != Some(es) {
        let refresh = |select: &Entity<Select>,
                       opts: Vec<SelectOption>,
                       value: &str,
                       t: Theme,
                       cx: &mut Context<Gallery>| {
            select.update(cx, |s, cx| {
                s.set_theme(t, cx);
                s.set_options(opts, cx);
                s.select_value(value, cx);
            });
        };
        refresh(
            &quick_variant,
            options(&VARIANTS, es),
            VARIANTS[shown_variant_ix].0,
            t,
            cx,
        );
        refresh(
            &quick_preset,
            options(&PRESETS, es),
            PRESETS[preset_ix].0,
            t,
            cx,
        );
        refresh(
            &palette,
            options(&PALETTES, es),
            PALETTES[palette_ix].0,
            t,
            cx,
        );
        refresh(
            &panel_variant,
            raw_options(&VARIANTS),
            VARIANTS[panel_variant_ix].0,
            t,
            cx,
        );
        refresh(
            &panel_preset,
            raw_options(&PRESETS),
            PRESETS[panel_preset_ix].0,
            t,
            cx,
        );
        colors_text.update(cx, |f, cx| f.set_theme(t, cx));
        let st = g.state::<State>();
        st.last_theme = Some(t);
        st.last_es = Some(es);
    } else {
        quick_variant.update(cx, |s, cx| s.select_value(VARIANTS[shown_variant_ix].0, cx));
        quick_preset.update(cx, |s, cx| s.select_value(PRESETS[preset_ix].0, cx));
        palette.update(cx, |s, cx| s.select_value(PALETTES[palette_ix].0, cx));
        panel_variant.update(cx, |s, cx| s.select_value(VARIANTS[panel_variant_ix].0, cx));
        panel_preset.update(cx, |s, cx| s.select_value(PRESETS[panel_preset_ix].0, cx));
    }

    // ---- the background itself --------------------------------------------------------------
    let resolved_paused = custom.paused.unwrap_or(paused);
    let mut bg = ChatBackground::new("cbg-stage", &t)
        .variant(variant_of(shown_variant_ix))
        .energy(custom.energy.unwrap_or(energy))
        .grain(custom.grain.unwrap_or(grain))
        .interactive(custom.interactive.unwrap_or(interactive))
        .paused(resolved_paused);
    // `busy(false)` tweens back (0.6 s `power2.inOut`) to the energy above.
    bg = bg.busy(busy);
    if let Some(preset) = preset_of(resolved_preset_ix) {
        bg = bg.preset(preset);
    }
    if let Some(count) = custom.blobs.or(blobs) {
        bg = bg.blobs(count);
    }
    if let Some(value) = custom.speed.or(speed) {
        bg = bg.speed(value);
    }
    if let Some(value) = custom.blur.or(blur) {
        bg = bg.blur(value);
    }
    if let Some(value) = custom.size {
        bg = bg.size(value);
    }
    if let Some(value) = custom.intensity {
        bg = bg.intensity(value);
    }
    if let Some(value) = custom.grain_strength {
        bg = bg.grain_strength(value);
    }
    if let Some(value) = custom.saturate {
        bg = bg.saturate(value);
    }
    if let Some(value) = custom.lean {
        bg = bg.lean(value);
    }
    if let Some(value) = custom.pattern_gap {
        bg = bg.pattern_gap(value);
    }
    if let Some(value) = custom.opacity {
        bg = bg.opacity(value);
    }
    if let Some(value) = custom.pattern_size {
        bg = bg.pattern_size(value);
    }
    if let Some(value) = custom.pattern_color {
        bg = bg.pattern_color(value);
    }
    if let Some(value) = custom.surface {
        bg = bg.surface(value);
    }
    if let Some(ms) = custom.fade_ms {
        bg = bg.fade_duration(Duration::from_millis(ms.round() as u64));
    }
    if let Some(ms) = custom.change_ms {
        bg = bg.change_duration(Duration::from_millis(ms.round() as u64));
    }
    if let Some(colors) = &custom.colors {
        bg = bg.colors(colors.clone());
    } else if let Some(colors) = palette_colors(palette_ix) {
        bg = bg.colors(colors);
    }
    for (index, slot) in custom.slots.iter().enumerate() {
        if let Some(color) = slot {
            bg = bg.color(index + 1, *color);
        }
    }
    if let Some(background) = custom.background {
        bg = bg.background(background);
    }

    // ---- demo stage: the chat over the background (`demo.css:9-25`) -------------------------
    let inner = (p.width - 48.0).max(200.0);
    // `@container (max-width: 26rem) { .cbg-stage { height: 20rem } }` (`demo.css:78-82`).
    let stage_height = if inner < 26.0 * 16.0 { 320.0 } else { 288.0 };
    let stage = div()
        .relative()
        .w_full()
        .h(px(stage_height))
        .rounded(px(24.0))
        .overflow_hidden()
        .bg(c.bg)
        .border_1()
        .border_color(c.outline_soft)
        .child(bg)
        .child(chat_preview(p, inner));

    // ---- quick controls (`demo.css:27-64`) --------------------------------------------------
    let cols = if inner >= 812.0 {
        3
    } else if inner >= 536.0 {
        2
    } else {
        1
    };
    let field_gap = 16.0;
    // 0.5 px of slack so DPI rounding never wraps the last field of a row.
    let field_w = (((inner - field_gap * (cols - 1) as f32) / cols as f32) - 0.5).max(150.0);
    let slider_w = (field_w - 54.0).clamp(120.0, 320.0);

    let badge = |text: SharedString| {
        div()
            .min_w(px(34.0))
            .h(px(30.0))
            .flex_none()
            .rounded_full()
            .bg(c.surface_3)
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(13.0))
            .text_color(c.text)
            .whitespace_nowrap()
            .child(text)
            .into_any_element()
    };

    let quick_row = |fields: Vec<AnyElement>| {
        let mut row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_start()
            .gap(px(field_gap));
        for field in fields {
            row = row.child(div().w(px(field_w)).flex_none().min_w_0().child(field));
        }
        row
    };

    let energy_slider = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .child(
            Slider::new("cbg-energy", &t)
                .range(0.0, 1.6)
                .value(energy)
                .step(0.05)
                .width(slider_w)
                .bubble(false)
                .format(|v| format!("{v:.2}").into())
                .on_change(state_slider(&p.this, |st, v| st.energy = v)),
        )
        .child(badge(format!("{energy:.2}").into()));

    let quick_controls = div()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(quick_row(vec![
            quick_field(p, p.tr("Variante", "Variant"), quick_variant.clone()),
            quick_field(p, p.tr("Preset", "Preset"), quick_preset.clone()),
            quick_field(p, p.tr("Paleta", "Palette"), palette.clone()),
        ]))
        .child(quick_row(vec![
            quick_field(
                p,
                p.tr("Capas", "Layers"),
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        Slider::new("cbg-blobs", &t)
                            .range(2.0, 5.0)
                            .value(shown_blobs as f32)
                            .step(1.0)
                            .width(slider_w)
                            .bubble(false)
                            .format(|v| format!("{v:.0}").into())
                            .on_change(state_slider(&p.this, |st, v| {
                                st.blobs = Some(v.round() as usize)
                            })),
                    )
                    .child(badge(format!("{shown_blobs:.0}").into()))
                    .into_any_element(),
            ),
            quick_field(
                p,
                p.tr("Velocidad", "Speed"),
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        Slider::new("cbg-speed", &t)
                            .range(0.0, 4.0)
                            .value(shown_speed)
                            .step(0.1)
                            .width(slider_w)
                            .bubble(false)
                            .format(|v| format!("{v:.1}×").into())
                            .on_change(state_slider(&p.this, |st, v| st.speed = Some(v))),
                    )
                    .child(badge(format!("{shown_speed:.1}×").into()))
                    .into_any_element(),
            ),
            quick_field(
                p,
                p.tr("Suavidad", "Softness"),
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        Slider::new("cbg-blur", &t)
                            .range(0.0, 1.0)
                            .value(shown_blur)
                            .step(0.05)
                            .width(slider_w)
                            .bubble(false)
                            .format(|v| format!("{v:.2}").into())
                            .on_change(state_slider(&p.this, |st, v| st.blur = Some(v))),
                    )
                    .child(badge(format!("{shown_blur:.2}").into()))
                    .into_any_element(),
            ),
        ]))
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .child(quick_switch(
                    p,
                    "cbg-grain",
                    p.tr("Grano", "Grain"),
                    grain,
                    state_toggle(&p.this, |st, on| st.grain = on),
                ))
                .child(quick_switch(
                    p,
                    "cbg-interactive",
                    p.tr("Sigue al puntero", "Follows the pointer"),
                    interactive,
                    state_toggle(&p.this, |st, on| st.interactive = on),
                ))
                .child(quick_switch(
                    p,
                    "cbg-paused",
                    p.tr("Pausa", "Pause"),
                    paused,
                    state_toggle(&p.this, |st, on| st.paused = on),
                )),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_end()
                .gap(px(16.0))
                .child(quick_field(p, p.tr("Energía", "Energy"), energy_slider))
                .child(busy_button(p, busy)),
        );

    let demo = div()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(stage)
        .child(quick_controls);

    // ---- "Personalizar" panel: every option of `customize.ts` plus the rest of the API ------
    let slider_width = customize::slider_width(p);
    let mut rows: Vec<AnyElement> = Vec::new();

    rows.push(customize::select_row(
        p,
        "variant",
        custom.variant.is_some(),
        panel_variant.clone(),
    ));
    rows.push(customize::select_row(
        p,
        "preset",
        custom.preset.is_some(),
        panel_preset.clone(),
    ));

    let range = |id: &'static str,
                 min: f32,
                 max: f32,
                 step: f32,
                 value: f32,
                 format: fn(f32) -> String,
                 set: fn(&mut Custom, f32)| {
        Slider::new(id, &t)
            .range(min, max)
            .value(value)
            .step(step)
            .width(slider_width)
            .bubble(false)
            .format(move |v| format(v).into())
            .on_change(custom_slider(&p.this, set))
    };

    rows.push(customize::slider_row(
        p,
        "energy",
        custom.energy.is_some(),
        range(
            "cbg-p-energy",
            0.0,
            1.6,
            0.05,
            custom.energy.unwrap_or(0.0),
            |v| format!("{v:.2}"),
            |c, v| c.energy = Some(v),
        ),
        format!("{:.2}", custom.energy.unwrap_or(0.0)),
    ));
    rows.push(customize::slider_row(
        p,
        "blobs",
        custom.blobs.is_some(),
        range(
            "cbg-p-blobs",
            2.0,
            5.0,
            1.0,
            custom.blobs.unwrap_or(2) as f32,
            |v| format!("{v:.0}"),
            |c, v| c.blobs = Some(v.round() as usize),
        ),
        format!("{:.0}", custom.blobs.unwrap_or(2)),
    ));
    rows.push(customize::slider_row(
        p,
        "size",
        custom.size.is_some(),
        range(
            "cbg-p-size",
            300.0,
            1400.0,
            50.0,
            custom.size.unwrap_or(800.0),
            |v| format!("{v:.0}px"),
            |c, v| c.size = Some(v),
        ),
        format!("{:.0}px", custom.size.unwrap_or(800.0)),
    ));
    rows.push(customize::slider_row(
        p,
        "blur",
        custom.blur.is_some(),
        range(
            "cbg-p-blur",
            0.0,
            1.0,
            0.05,
            custom.blur.unwrap_or(1.0),
            |v| format!("{v:.2}"),
            |c, v| c.blur = Some(v),
        ),
        format!("{:.2}", custom.blur.unwrap_or(1.0)),
    ));
    rows.push(customize::slider_row(
        p,
        "intensity",
        custom.intensity.is_some(),
        range(
            "cbg-p-intensity",
            0.0,
            2.0,
            0.05,
            custom.intensity.unwrap_or(1.0),
            |v| format!("{v:.2}"),
            |c, v| c.intensity = Some(v),
        ),
        format!("{:.2}", custom.intensity.unwrap_or(1.0)),
    ));
    rows.push(customize::slider_row(
        p,
        "speed",
        custom.speed.is_some(),
        range(
            "cbg-p-speed",
            0.0,
            4.0,
            0.1,
            custom.speed.unwrap_or(1.0),
            |v| format!("{v:.1}×"),
            |c, v| c.speed = Some(v),
        ),
        format!("{:.1}×", custom.speed.unwrap_or(1.0)),
    ));
    rows.push(customize::toggle_row(
        p,
        "grain",
        custom.grain.is_some(),
        Toggle::new("cbg-p-grain", &t)
            .on(custom.grain.unwrap_or(true))
            .on_change(custom_toggle(&p.this, |c, on| c.grain = Some(on))),
    ));
    rows.push(customize::slider_row(
        p,
        "grainStrength",
        custom.grain_strength.is_some(),
        range(
            "cbg-p-grain-strength",
            0.0,
            1.0,
            0.05,
            custom.grain_strength.unwrap_or(0.3),
            |v| format!("{v:.2}"),
            |c, v| c.grain_strength = Some(v),
        ),
        format!("{:.2}", custom.grain_strength.unwrap_or(0.3)),
    ));
    rows.push(customize::toggle_row(
        p,
        "interactive",
        custom.interactive.is_some(),
        Toggle::new("cbg-p-interactive", &t)
            .on(custom.interactive.unwrap_or(false))
            .on_change(custom_toggle(&p.this, |c, on| c.interactive = Some(on))),
    ));
    rows.push(customize::toggle_row(
        p,
        "paused",
        custom.paused.is_some(),
        Toggle::new("cbg-p-paused", &t)
            .on(custom.paused.unwrap_or(false))
            .on_change(custom_toggle(&p.this, |c, on| c.paused = Some(on))),
    ));
    rows.push(customize::text_row(
        p,
        "colors",
        custom.colors.is_some(),
        colors_text.clone(),
    ));
    let slot_defaults = [0xFFFFFF, 0x181818, 0xFFFFFF, 0x181818];
    for (slot, default) in slot_defaults.iter().enumerate() {
        let field = ColorField::new(format!("cbg-p-color{}", slot + 1), &t)
            .color(custom.slots[slot].unwrap_or(rgb(*default)))
            .w_full()
            .on_change(custom_color(&p.this, move |c, color| {
                c.slots[slot] = Some(color)
            }));
        rows.push(customize::color_row(
            p,
            match slot {
                0 => "color1",
                1 => "color2",
                2 => "color3",
                _ => "color4",
            },
            custom.slots[slot].is_some(),
            field,
        ));
    }
    rows.push(customize::color_row(
        p,
        "backgroundColor",
        custom.background.is_some(),
        ColorField::new("cbg-p-background", &t)
            .color(custom.background.unwrap_or(rgb(0x000000)))
            .w_full()
            .on_change(custom_color(&p.this, |c, color| c.background = Some(color))),
    ));
    rows.push(customize::slider_row(
        p,
        "saturate",
        custom.saturate.is_some(),
        range(
            "cbg-p-saturate",
            60.0,
            260.0,
            10.0,
            custom.saturate.unwrap_or(150.0),
            |v| format!("{v:.0}%"),
            |c, v| c.saturate = Some(v),
        ),
        format!("{:.0}%", custom.saturate.unwrap_or(150.0)),
    ));
    rows.push(customize::slider_row(
        p,
        "lean",
        custom.lean.is_some(),
        range(
            "cbg-p-lean",
            0.0,
            80.0,
            2.0,
            custom.lean.unwrap_or(28.0),
            |v| format!("{v:.0}px"),
            |c, v| c.lean = Some(v),
        ),
        format!("{:.0}px", custom.lean.unwrap_or(28.0)),
    ));
    rows.push(customize::slider_row(
        p,
        "patternGap",
        custom.pattern_gap.is_some(),
        range(
            "cbg-p-pattern-gap",
            12.0,
            48.0,
            2.0,
            custom.pattern_gap.unwrap_or(22.0),
            |v| format!("{v:.0}px"),
            |c, v| c.pattern_gap = Some(v),
        ),
        format!("{:.0}px", custom.pattern_gap.unwrap_or(22.0)),
    ));
    rows.push(customize::slider_row(
        p,
        "opacity",
        custom.opacity.is_some(),
        range(
            "cbg-p-opacity",
            0.0,
            1.0,
            0.05,
            custom.opacity.unwrap_or(1.0),
            |v| format!("{v:.2}"),
            |c, v| c.opacity = Some(v),
        ),
        format!("{:.2}", custom.opacity.unwrap_or(1.0)),
    ));
    rows.push(customize::slider_row(
        p,
        "patternSize",
        custom.pattern_size.is_some(),
        range(
            "cbg-p-pattern-size",
            0.0,
            4.0,
            0.1,
            custom.pattern_size.unwrap_or(1.1),
            |v| format!("{v:.1}px"),
            |c, v| c.pattern_size = Some(v),
        ),
        format!("{:.1}px", custom.pattern_size.unwrap_or(1.1)),
    ));
    rows.push(customize::color_row(
        p,
        "patternColor",
        custom.pattern_color.is_some(),
        ColorField::new("cbg-p-pattern-color", &t)
            .color(custom.pattern_color.unwrap_or(rgb(roles.on_surface)))
            .w_full()
            .on_change(custom_color(&p.this, |c, color| {
                c.pattern_color = Some(color)
            })),
    ));
    rows.push(customize::color_row(
        p,
        "surface",
        custom.surface.is_some(),
        ColorField::new("cbg-p-surface", &t)
            .color(custom.surface.unwrap_or(rgb(roles.surface_container_low)))
            .w_full()
            .on_change(custom_color(&p.this, |c, color| c.surface = Some(color))),
    ));
    rows.push(customize::slider_row(
        p,
        "fade",
        custom.fade_ms.is_some(),
        range(
            "cbg-p-fade",
            200.0,
            3000.0,
            100.0,
            custom.fade_ms.unwrap_or(1000.0),
            |v| format!("{v:.0}ms"),
            |c, v| c.fade_ms = Some(v),
        ),
        format!("{:.0}ms", custom.fade_ms.unwrap_or(1000.0)),
    ));
    rows.push(customize::slider_row(
        p,
        "change",
        custom.change_ms.is_some(),
        range(
            "cbg-p-change",
            100.0,
            2000.0,
            100.0,
            custom.change_ms.unwrap_or(700.0),
            |v| format!("{v:.0}ms"),
            |c, v| c.change_ms = Some(v),
        ),
        format!("{:.0}ms", custom.change_ms.unwrap_or(700.0)),
    ));

    let has_changes = custom.any();
    let reset = reset_button(p, has_changes);
    let live = rows.len();
    let panel = customize::panel(p, live, reset, rows);

    // ---- code ------------------------------------------------------------------------------
    let code_section = div()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            div()
                .text_size(px(15.0))
                .font_weight(FontWeight::MEDIUM)
                .child(p.tr("Código", "Code")),
        )
        .child(
            div()
                .rounded(px(16.0))
                .bg(c.surface_1)
                .flex()
                .flex_col()
                .child(p.code_block("chat-background-configured"))
                .child(p.code_block("chat-background-options"))
                .child(p.code_block("chat-background-live")),
        )
        .into_any_element();

    let parity = p.caption(p.tr(
        "Paridad web: manchas primary-container / tertiary-container de 800 px (saturación 150 %) que orbitan 10 s y 15 s; con energía e: 10 − 3,5·e y 15 − 4,5·e, opacidad .5 + .15·e, escala (1 + .1·e)·scale. Ocupado lleva a energía 1,6 y escala 1,8 en 0,8 s power2.out y vuelve en 0,6 s power2.inOut. GPUI no tiene degradado radial ni blur: se aproxima con anillos concéntricos; el grano es un moteado fijo con semilla.",
        "Web parity: 800 px primary-container / tertiary-container blobs (150 % saturation) orbiting in 10 s and 15 s; with energy e: 10 − 3.5·e and 15 − 4.5·e, opacity .5 + .15·e, scale (1 + .1·e)·scale. Busy goes to energy 1.6 and scale 1.8 in 0.8 s power2.out and back in 0.6 s power2.inOut. GPUI has no radial gradient or blur: concentric rings approximate it; the grain is a fixed seeded speckle.",
    ));

    p.section_page(
        p.tr(
            "El fondo vivo del chat: manchas, aurora, malla, puntos, cuadrícula o superficie tonal, con grano y energía. La demo replica la del web y el panel Personalizar mueve todas las opciones en vivo.",
            "The chat's living background: blobs, aurora, mesh, dots, grid or a tonal surface, with grain and energy. The demo mirrors the web one and the Customize panel drives every option live.",
        ),
        vec![
            p.example(
                p.tr("Demo", "Demo"),
                Some(p.tr(
                    "Igual que la demo web: variante, preset y paleta, más las capas, la velocidad, la suavidad, los tres interruptores, la energía y el estado ocupado.",
                    "Like the web demo: variant, preset and palette, plus layers, speed, softness, the three switches, energy and the busy state.",
                )),
                demo,
                Some("chat-background"),
            ),
            panel,
            p.example(
                p.tr("Nota de paridad", "Parity note"),
                None,
                parity,
                None,
            ),
            code_section,
        ],
    )
}

/// The demo chat: static bubbles matching `chat.css` over the live background, plus the 64 px
/// composer (`chat.css:24-74,132-202`; `demo.css:9-25`). Decorative: the demo is about the
/// background, so the composer does not take input.
fn chat_preview(p: &P, stage_width: f32) -> AnyElement {
    let t = p.t;
    let c = t.colors;
    let max_w = stage_width * 0.8;
    div()
        .relative()
        .size_full()
        .flex()
        .flex_col()
        .child(
            div()
                .relative()
                .flex_1()
                .min_h(px(0.0))
                .flex()
                .flex_col()
                .justify_end()
                .gap(px(12.0))
                .px(px(16.0))
                .pt(px(16.0))
                .pb(px(72.0))
                .child(bubble(
                    p,
                    false,
                    max_w,
                    p.tr(
                        "Hola. Cambia el fondo con los controles de abajo.",
                        "Hi. Change the background with the controls below.",
                    ),
                ))
                .child(bubble(
                    p,
                    true,
                    max_w,
                    p.tr("¿Y se nota al escribir?", "Does it show while typing?"),
                )),
        )
        .child(
            div()
                .flex_none()
                .flex()
                .flex_row()
                .items_end()
                .gap(px(8.0))
                .p(px(8.0))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .min_h(px(64.0))
                        .px(px(16.0))
                        .py(px(18.0))
                        .flex()
                        .items_center()
                        .child(
                            div()
                                .text_size(px(20.0))
                                .text_color(Rgba { a: 0.5, ..c.text })
                                .whitespace_nowrap()
                                .child(p.tr("Escribe un mensaje…", "Type a message…")),
                        ),
                )
                .child(
                    div()
                        .size(px(64.0))
                        .flex_none()
                        .rounded_full()
                        .bg(Rgba { a: 0.40, ..c.bg })
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(mk_ui::icon_in(
                            mk_ui::CHAT_ACTION_ICON_SET,
                            Icon::Send,
                            22.0,
                            c.text,
                        )),
                ),
        )
        .into_any_element()
}

/// One glass bubble (`chat.css:43-74`): user `on-background` at 62 % with background ink, right
/// aligned; assistant background at 58 % with `on-surface` ink, left aligned. 32 px radius,
/// 16/24 padding, 16 px / 500 text.
fn bubble(p: &P, user: bool, max_w: f32, text: &'static str) -> AnyElement {
    let c = p.t.colors;
    let (bg, fg) = if user {
        (Rgba { a: 0.62, ..c.text }, c.bg)
    } else {
        (Rgba { a: 0.58, ..c.bg }, c.text)
    };
    div()
        .w_full()
        .flex()
        .flex_row()
        .when(user, |d| d.justify_end())
        .when(!user, |d| d.justify_start())
        .child(
            div()
                .max_w(px(max_w))
                .rounded(px(32.0))
                .bg(bg)
                .text_color(fg)
                .text_size(px(16.0))
                .font_weight(FontWeight::MEDIUM)
                .line_height(px(20.8))
                .px(px(24.0))
                .py(px(16.0))
                .child(text),
        )
        .into_any_element()
}

/// A label over its control (`demo.css:33-40`).
fn quick_field(p: &P, label: &'static str, control: impl IntoElement) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .min_w(px(0.0))
        .child(
            div()
                .text_size(px(12.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.t.colors.muted)
                .whitespace_nowrap()
                .child(label),
        )
        .child(control)
        .into_any_element()
}

/// A pill switch (`demo.css:47-64`).
fn quick_switch(
    p: &P,
    id: &'static str,
    label: &'static str,
    on: bool,
    change: impl Fn(bool, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    let c = p.t.colors;
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .pl(px(8.0))
        .pr(px(14.0))
        .py(px(6.0))
        .rounded_full()
        .bg(c.surface_3)
        .child(Toggle::new(id, &p.t).on(on).on_change(change))
        .child(
            div()
                .text_size(px(13.0))
                .text_color(c.text)
                .whitespace_nowrap()
                .child(label),
        )
        .into_any_element()
}

/// The onboarding "busy" action (`engine.ts:656-674`).
fn busy_button(p: &P, busy: bool) -> AnyElement {
    let this = p.this.clone();
    let label = if busy {
        p.tr("Volver al reposo", "Back to rest")
    } else {
        p.tr("Ocupado", "Busy")
    };
    Button::tonal("cbg-busy", &p.t, label)
        .icon(Icon::Bolt)
        .on_click(
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut gpui::App| {
                this.update(cx, |g, cx| {
                    let st = g.state::<State>();
                    st.busy = !st.busy;
                    cx.notify();
                });
            },
        )
        .into_any_element()
}

/// "Restablecer": clears every touched panel value and puts its controls back at their defaults
/// (`customize-panel.ts:144-161`).
fn reset_button(p: &P, enabled: bool) -> AnyElement {
    let this = p.this.clone();
    Button::outlined("cbg-reset", &p.t, p.tr("Restablecer", "Reset"))
        .icon(Icon::Update)
        .size(ButtonSize::Sm)
        .disabled(!enabled)
        .on_click(
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut gpui::App| {
                this.update(cx, |g, cx| {
                    let (variant, preset, field) = {
                        let st = g.state::<State>();
                        st.custom = Custom::default();
                        (
                            st.panel_variant.clone(),
                            st.panel_preset.clone(),
                            st.colors_text.clone(),
                        )
                    };
                    if let Some(select) = variant {
                        select.update(cx, |s, cx| s.select_value(VARIANTS[0].0, cx));
                    }
                    if let Some(select) = preset {
                        select.update(cx, |s, cx| s.select_value(PRESETS[0].0, cx));
                    }
                    if let Some(field) = field {
                        field.update(cx, |f, cx| f.set_text("", cx));
                    }
                    cx.notify();
                });
            },
        )
        .into_any_element()
}
