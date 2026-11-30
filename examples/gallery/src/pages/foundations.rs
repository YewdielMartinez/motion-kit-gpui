//! Fundamentos: colors, typography, spacing, radii and motion.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, AnyElement, ElementId, FontWeight, IntoElement, Rgba,
    SharedString, div, prelude::*, px,
};
use mk_theme::{Radius, Spacing, motion, motion::CubicBezier, rgb};
use mk_ui::{Button, CardTone, FocusCard, Icon, SegmentedControl, contrast};

use super::P;
use crate::app::{Gallery, hex, hex_of};

/// Motion curves shown on the page: token, name, values, use.
const CURVES: [(CubicBezier, &str, &str, &str); 5] = [
    (
        motion::CLICK,
        "CLICK",
        "Rebote corto al pulsar (escala 0,97 → 1).",
        "Short bounce on press (scale 0.97 → 1).",
    ),
    (
        motion::POP,
        "POP",
        "Entrada de popovers y menús, con un leve sobrepaso.",
        "Popovers and menus coming in, with a slight overshoot.",
    ),
    (
        motion::SHEET,
        "SHEET",
        "Hojas y paneles que se deslizan: rápido al inicio, suave al final.",
        "Sliding sheets and panels: fast start, soft landing.",
    ),
    (
        motion::WIPE,
        "WIPE",
        "Barridos de progreso y cambios de pestaña.",
        "Progress wipes and tab changes.",
    ),
    (
        motion::SHAKE,
        "SHAKE",
        "Sacudida de error (campo inválido).",
        "Error shake (invalid field).",
    ),
];

/// Playback speeds of the motion demos: the three tokens and a slow one to see the shape.
const SPEEDS: [(Duration, &str); 4] = [
    (motion::duration::FAST, "FAST · 120 ms"),
    (motion::duration::BASE, "BASE · 200 ms"),
    (motion::duration::SLOW, "SLOW · 320 ms"),
    (Duration::from_millis(1200), "1,2 s"),
];

/// A titled group of color tokens: title, note, (name, color).
type ColorGroup = (&'static str, &'static str, Vec<(&'static str, Rgba)>);

impl Gallery {
    /// Columns and tile width for a grid that fills `inner` px.
    pub(super) fn grid(inner: f32, min_tile: f32, gap: f32) -> (usize, f32) {
        let cols = (((inner + gap) / (min_tile + gap)).floor() as usize).max(1);
        let w = (inner - gap * (cols as f32 - 1.0)) / cols as f32;
        (cols, w.floor())
    }

    fn color_tile(&self, p: &P, name: &'static str, color: Rgba, w: f32) -> AnyElement {
        let c = p.t.colors;
        let hexv = hex_of(color);
        let alpha = color.a < 1.0;
        let shown = if alpha {
            format!("{hexv} · {:.0} %", color.a * 100.0)
        } else {
            hexv.clone()
        };
        let ring = contrast(Rgba { a: 1.0, ..color }, c.surface_2) < 1.3;
        FocusCard::new(format!("color-{name}"), &p.t)
            .tone(CardTone::High)
            .radius(12.0)
            .on_click(Gallery::copy_on_click(&p.this, hexv, name))
            .w(px(w))
            .p(px(6.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .h(px(52.0))
                    .w_full()
                    .rounded(px(8.0))
                    .bg(color)
                    .when(ring, |d| d.border_1().border_color(c.outline_soft)),
            )
            .child(
                div()
                    .px(px(4.0))
                    .pb(px(4.0))
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .font_weight(FontWeight::MEDIUM)
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(name),
                    )
                    .child(
                        div()
                            .font_family(p.t.typography.mono_family)
                            .text_size(px(12.0))
                            .text_color(c.muted)
                            .whitespace_nowrap()
                            .child(shown),
                    ),
            )
            .into_any_element()
    }

    pub fn page_colors(&mut self, p: &P) -> AnyElement {
        let c = p.t.colors;
        let inner = p.width - 48.0;
        let (_, w) = Self::grid(inner, 140.0, 12.0);
        let groups: [ColorGroup; 5] = [
            (
                p.tr("Superficies", "Surfaces"),
                p.tr(
                    "Las zonas se separan por tono, de bg a surface_4. Nunca con líneas.",
                    "Zones are separated by tone, from bg to surface_4. Never with lines.",
                ),
                vec![
                    ("bg", c.bg),
                    ("surface_0", c.surface_0),
                    ("surface_1", c.surface_1),
                    ("surface_2", c.surface_2),
                    ("surface_3", c.surface_3),
                    ("surface_4", c.surface_4),
                ],
            ),
            (
                p.tr("Texto y contornos", "Text and outlines"),
                p.tr(
                    "outline_soft es el único borde permitido: 1 px en superficies flotantes.",
                    "outline_soft is the only border allowed: 1 px on floating surfaces.",
                ),
                vec![
                    ("text", c.text),
                    ("muted", c.muted),
                    ("outline", c.outline),
                    ("outline_soft", c.outline_soft),
                ],
            ),
            (
                p.tr("Acento", "Accent"),
                p.tr(
                    "accent es señal (foco, progreso, medidores). accent_strong es acción: un solo ActionButton por vista.",
                    "accent is signal (focus, progress, meters). accent_strong is action: one ActionButton per view.",
                ),
                vec![
                    ("accent", c.accent),
                    ("on_accent", c.on_accent),
                    ("accent_strong", c.accent_strong),
                    ("accent_strong_hover", c.accent_strong_hover),
                    ("accent_strong_press", c.accent_strong_press),
                    ("on_accent_strong", c.on_accent_strong),
                ],
            ),
            (
                p.tr("Estados", "States"),
                p.tr(
                    "Legibles como texto sobre bg y surface_0..2 (≥ 4,5:1); on_* es la tinta sobre su relleno.",
                    "Legible as text on bg and surface_0..2 (≥ 4.5:1); on_* is the ink on its fill.",
                ),
                vec![
                    ("success", c.success),
                    ("on_success", c.on_success),
                    ("warning", c.warning),
                    ("on_warning", c.on_warning),
                    ("info", c.info),
                    ("on_info", c.on_info),
                    ("error", c.error),
                ],
            ),
            (
                p.tr("Capas", "Overlays"),
                p.tr(
                    "scrim detrás de hojas y diálogos; glass es el tinte de las zonas translúcidas.",
                    "scrim behind sheets and dialogs; glass tints the translucent zones.",
                ),
                vec![("scrim", c.scrim), ("glass", c.glass)],
            ),
        ];
        let mut blocks = Vec::new();
        for (ix, (title, note, items)) in groups.into_iter().enumerate() {
            let tiles = items
                .into_iter()
                .map(|(n, col)| self.color_tile(p, n, col, w));
            let stage = div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(px(12.0))
                .children(tiles);
            blocks.push(p.example(title, Some(note), stage, (ix == 0).then_some("colors")));
        }
        // Terminal palette.
        let (_, aw) = Self::grid(inner, 96.0, 8.0);
        let ansi = (0..16).map(|i| {
            let v = p.t.terminal.ansi[i];
            FocusCard::new(format!("ansi-{i}"), &p.t)
                .tone(CardTone::High)
                .radius(10.0)
                .on_click(Gallery::copy_on_click(
                    &p.this,
                    hex(v),
                    format!("ansi[{i}]"),
                ))
                .w(px(aw))
                .p(px(4.0))
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(div().h(px(28.0)).rounded(px(6.0)).bg(rgb(v)))
                .child(
                    div()
                        .px(px(4.0))
                        .pb(px(2.0))
                        .flex()
                        .justify_between()
                        .font_family(p.t.typography.mono_family)
                        .text_size(px(11.0))
                        .text_color(c.muted)
                        .child(format!("{i}"))
                        .child(hex(v)),
                )
        });
        blocks.push(
            p.example(
                p.tr("Paleta de terminal", "Terminal palette"),
                Some(p.tr(
                    "16 colores ANSI de theme.terminal, afinados para cada modo.",
                    "16 ANSI colors from theme.terminal, tuned per mode.",
                )),
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(8.0))
                    .children(ansi),
                None,
            ),
        );
        p.page(
            p.tr("Fundamentos", "Foundations"),
            p.tr("Colores", "Colors"),
            p.tr(
                "Los tokens de mk_theme en el modo y el acento activos. Haz clic (o Tab + Enter) en una muestra para copiar su hex.",
                "The mk_theme tokens in the current mode and accent. Click (or Tab + Enter) a swatch to copy its hex.",
            ),
            blocks,
        )
    }

    pub fn page_typography(&mut self, p: &P) -> AnyElement {
        let t = p.t;
        let c = t.colors;
        let ty = t.typography;
        let narrow = p.width < 560.0;
        let sizes: [(&str, f32, &str, &str); 7] = [
            (
                "ui_size_display",
                ty.ui_size_display,
                "Pantalla 28",
                "Display 28",
            ),
            (
                "ui_size_xl",
                ty.ui_size_xl,
                "Título grande 20",
                "Large title 20",
            ),
            (
                "ui_size_lg",
                ty.ui_size_lg,
                "Título de panel 15",
                "Panel title 15",
            ),
            (
                "ui_size_body",
                ty.ui_size_body,
                "Cuerpo de chat y botones de acción 14",
                "Chat body and action buttons 14",
            ),
            (
                "ui_size_md",
                ty.ui_size_md,
                "Texto de interfaz por defecto 13",
                "Default UI text 13",
            ),
            (
                "ui_size_sm",
                ty.ui_size_sm,
                "Secundario, chips y metadatos 12",
                "Secondary, chips and meta 12",
            ),
            (
                "ui_size_xs",
                ty.ui_size_xs,
                "Microetiquetas y cabeceras de sección 11",
                "Micro labels and section headers 11",
            ),
        ];
        let scale = div()
            .flex()
            .flex_col()
            .gap(px(18.0))
            .children(sizes.into_iter().map(|(token, size, es, en)| {
                let meta = div()
                    .w(px(150.0))
                    .flex_none()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .font_family(ty.mono_family)
                            .text_size(px(12.0))
                            .text_color(c.text)
                            .child(token),
                    )
                    .child(p.caption(format!("{size:.0} px")));
                let sample = div()
                    .min_w_0()
                    .flex_1()
                    .text_size(px(size))
                    .line_height(px((size * 1.3).round()))
                    .child(p.l.t(es, en));
                if narrow {
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(meta)
                        .child(sample)
                } else {
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(24.0))
                        .child(meta)
                        .child(sample)
                }
            }));
        let weights = p.row(32.0).children(
            [
                ("Regular · 400", FontWeight::NORMAL),
                ("Medium · 500", FontWeight::MEDIUM),
                ("SemiBold · 600", FontWeight::SEMIBOLD),
            ]
            .into_iter()
            .map(|(label, w)| {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(div().text_size(px(28.0)).font_weight(w).child("Aa Gg 0123"))
                    .child(p.caption(label))
            }),
        );
        let mono = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .font_family(ty.mono_family)
                    .text_size(px(ty.mono_size))
                    .line_height(px((ty.mono_size * ty.mono_line_height).round()))
                    .flex()
                    .flex_col()
                    .child("fn main() -> anyhow::Result<()> {")
                    .child("    let theme = Theme::dark(); // 0 1 l I O")
                    .child("}"),
            )
            .child(p.caption(format!(
                "Geist Mono · mono_size {:.0} · mono_line_height {:.2}",
                ty.mono_size, ty.mono_line_height
            )));
        p.page(
            p.tr("Fundamentos", "Foundations"),
            p.tr("Tipografía", "Typography"),
            p.tr(
                "DM Sans para toda la interfaz y Geist Mono solo para código. Ambas van embebidas (OFL) y se registran con mk_theme::fonts::embedded().",
                "DM Sans for the whole UI and Geist Mono for code only. Both are embedded (OFL) and registered with mk_theme::fonts::embedded().",
            ),
            vec![
                p.example(
                    p.tr("Escala", "Scale"),
                    Some(p.tr(
                        "Siete tamaños en theme.typography. La interfaz vive entre 11 y 15.",
                        "Seven sizes in theme.typography. The UI lives between 11 and 15.",
                    )),
                    scale,
                    Some("typography"),
                ),
                p.example(p.tr("Pesos de DM Sans", "DM Sans weights"), None, weights, None),
                p.example(
                    p.tr("Monoespaciada", "Monospace"),
                    Some(p.tr(
                        "Para código, rutas y valores copiables.",
                        "For code, paths and copyable values.",
                    )),
                    mono,
                    None,
                ),
            ],
        )
    }

    pub fn page_spacing(&mut self, p: &P) -> AnyElement {
        let c = p.t.colors;
        let steps = [
            ("S1", Spacing::S1),
            ("S2", Spacing::S2),
            ("S3", Spacing::S3),
            ("S4", Spacing::S4),
            ("S6", Spacing::S6),
            ("S8", Spacing::S8),
            ("S10", Spacing::S10),
            ("S12", Spacing::S12),
            ("S16", Spacing::S16),
        ];
        let rows = div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .children(steps.into_iter().map(|(n, v)| {
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(16.0))
                    .child(
                        div()
                            .w(px(110.0))
                            .flex_none()
                            .font_family(p.t.typography.mono_family)
                            .text_size(px(12.0))
                            .child(format!("Spacing::{n}")),
                    )
                    .child(
                        div()
                            .w(px(48.0))
                            .flex_none()
                            .child(p.caption(format!("{v:.0} px")).whitespace_nowrap()),
                    )
                    .child(
                        div()
                            .h(px(16.0))
                            .w(px(v * 4.0))
                            .flex_none()
                            .rounded(px(4.0))
                            .bg(c.accent),
                    )
                    .child(
                        p.caption(format!("× 4 = {:.0}", v * 4.0))
                            .whitespace_nowrap(),
                    )
            }));
        // A real layout annotated with its spacing.
        let sample = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(px(24.0))
            .child(
                div()
                    .p(px(Spacing::S4))
                    .rounded(px(12.0))
                    .bg(c.surface_2)
                    .flex()
                    .flex_col()
                    .gap(px(Spacing::S2))
                    .children((0..3).map(|i| {
                        div()
                            .h(px(28.0))
                            .w(px(180.0 - i as f32 * 30.0))
                            .rounded(px(Radius::PILL))
                            .bg(c.surface_3)
                    })),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .gap(px(4.0))
                    .child(p.caption(p.tr("padding: S4 · 16 px", "padding: S4 · 16 px")))
                    .child(p.caption(p.tr("separación: S2 · 8 px", "gap: S2 · 8 px")))
                    .child(p.caption(p.tr(
                        "radio: Radius::PILL · 10 px",
                        "radius: Radius::PILL · 10 px",
                    ))),
            );
        p.page(
            p.tr("Fundamentos", "Foundations"),
            p.tr("Espaciado", "Spacing"),
            p.tr(
                "Una escala de múltiplos de 4 px. Las barras están dibujadas a 4× para que se lean.",
                "A scale of multiples of 4 px. Bars are drawn at 4× so they read.",
            ),
            vec![
                p.example(p.tr("Escala", "Scale"), None, rows, Some("spacing")),
                p.example(p.tr("En uso", "In use"), None, sample, None),
            ],
        )
    }

    pub fn page_radii(&mut self, p: &P) -> AnyElement {
        let c = p.t.colors;
        let radii: [(&str, f32, &str, &str); 9] = [
            ("CHIP", Radius::CHIP, "Etiquetas, kbd", "Tags, kbd"),
            (
                "CONTROL",
                Radius::CONTROL,
                "Campos, selects",
                "Inputs, selects",
            ),
            (
                "PILL",
                Radius::PILL,
                "Estado activo, filas",
                "Active state, rows",
            ),
            ("SM", Radius::SM, "Tarjetas pequeñas", "Small cards"),
            ("MD", Radius::MD, "Tarjetas", "Cards"),
            ("LG", Radius::LG, "Hojas", "Sheets"),
            ("XL", Radius::XL, "Diálogos", "Dialogs"),
            ("R4XL", Radius::R4XL, "Islas flotantes", "Floating islands"),
            ("XS", Radius::XS, "= CONTROL", "= CONTROL"),
        ];
        let inner = p.width - 48.0;
        let (_, w) = Self::grid(inner, 150.0, 16.0);
        let tiles = radii.into_iter().map(|(n, r, es, en)| {
            div()
                .w(px(w))
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .h(px(96.0))
                        .w_full()
                        .rounded(px(r))
                        .bg(c.surface_3)
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(20.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(c.muted)
                        .child(format!("{r:.0}")),
                )
                .child(
                    div()
                        .font_family(p.t.typography.mono_family)
                        .text_size(px(12.0))
                        .child(format!("Radius::{n}")),
                )
                .child(p.caption(p.l.t(es, en)))
        });
        p.page(
            p.tr("Fundamentos", "Foundations"),
            p.tr("Radios", "Radii"),
            p.tr(
                "Todo lo que contiene contenido es una tarjeta redondeada. El estado activo es una píldora gris de radio 10.",
                "Everything that holds content is a rounded card. The active state is a grey pill of radius 10.",
            ),
            vec![p.example(
                p.tr("Escala", "Scale"),
                None,
                div().flex().flex_row().flex_wrap().gap(px(16.0)).children(tiles),
                Some("radii"),
            )],
        )
    }

    pub fn page_motion(&mut self, p: &P) -> AnyElement {
        let t = p.t;
        let c = t.colors;
        let speed = self.demo.motion_speed.min(SPEEDS.len() - 1);
        let dur = SPEEDS[speed].0;
        let plot_w = 136.0;
        let plot_h = 88.0;
        let travel = (p.width - 48.0 - plot_w - 24.0 - 16.0 - 140.0).clamp(120.0, 420.0);
        let this = p.this.clone();
        let speed_ctl = SegmentedControl::new("motion-speed", &t, SPEEDS.map(|s| s.1))
            .compact(p.width < 640.0)
            .track(c.surface_2)
            .selected(speed)
            .on_change(move |ix, _, cx| {
                this.update(cx, |g, cx| {
                    g.demo.motion_speed = ix;
                    cx.notify();
                })
            });
        let play_all = Button::tonal("motion-all", &t, p.tr("Reproducir todas", "Play all"))
            .icon(Icon::Send)
            .on_click({
                let this = p.this.clone();
                move |_, _, cx| {
                    this.update(cx, |g, cx| {
                        for r in &mut g.demo.motion_runs {
                            *r += 1;
                        }
                        cx.notify();
                    })
                }
            });

        let rows = CURVES.iter().enumerate().map(|(i, (curve, name, es, en))| {
            let curve = *curve;
            // Plot: 33 pixel dots of the curve, y from -0.25 to 1.5 (CLICK and SHAKE overshoot).
            let (ymin, ymax) = (-0.25_f32, 1.5_f32);
            let to_y = |v: f32| plot_h - (v - ymin) / (ymax - ymin) * plot_h;
            let mut plot = div()
                .relative()
                .w(px(plot_w))
                .h(px(plot_h))
                .flex_none()
                .rounded(px(10.0))
                .bg(c.surface_2);
            // Guides at 0 and 1: dotted, pixel style.
            for v in [0.0_f32, 1.0] {
                for k in 0..(plot_w as usize / 6) {
                    plot = plot.child(
                        div()
                            .absolute()
                            .left(px(k as f32 * 6.0 + 2.0))
                            .top(px(to_y(v).round()))
                            .w(px(2.0))
                            .h(px(1.0))
                            .bg(c.outline_soft),
                    );
                }
            }
            let n = 33;
            for k in 0..n {
                let x = k as f32 / (n - 1) as f32;
                let y = curve.solve(x);
                plot = plot.child(
                    div()
                        .absolute()
                        .left(px((8.0 + x * (plot_w - 19.0)).round()))
                        .top(px((to_y(y) - 1.5).round()))
                        .size(px(3.0))
                        .bg(c.accent),
                );
            }

            let runs = self.demo.motion_runs[i];
            let ball = div()
                .absolute()
                .top(px(9.0))
                .left(px(0.0))
                .size(px(14.0))
                .rounded(px(4.0))
                .bg(c.accent);
            let ball: AnyElement = if runs == 0 {
                ball.into_any_element()
            } else {
                ball.with_animation(
                    ElementId::Name(SharedString::from(format!("mv-{i}-{runs}"))),
                    Animation::new(dur).with_easing(curve.easing()),
                    move |el, v| el.left(px(v * travel)),
                )
                .into_any_element()
            };
            let track = div()
                .relative()
                .w(px(travel + 14.0))
                .h(px(32.0))
                .rounded(px(8.0))
                .bg(c.surface_2)
                .child(
                    div()
                        .absolute()
                        .top(px(15.0))
                        .left(px(7.0))
                        .w(px(travel))
                        .h(px(2.0))
                        .bg(c.surface_3),
                )
                .child(ball);
            let this = p.this.clone();
            let play = Button::ghost(format!("play-{i}"), &t, p.tr("Reproducir", "Play"))
                .icon(Icon::Send)
                .on_click(move |_, _, cx| {
                    this.update(cx, |g, cx| {
                        g.demo.motion_runs[i] += 1;
                        cx.notify();
                    })
                });
            let info = div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .min_w(px(180.0))
                .flex_1()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            div()
                                .whitespace_nowrap()
                                .font_family(t.typography.mono_family)
                                .text_size(px(13.0))
                                .font_weight(FontWeight::MEDIUM)
                                .child(format!("motion::{name}")),
                        )
                        .child(
                            div()
                                .whitespace_nowrap()
                                .font_family(t.typography.mono_family)
                                .text_size(px(11.0))
                                .text_color(c.muted)
                                .child(format!(
                                    "({}, {}, {}, {})",
                                    curve.x1, curve.y1, curve.x2, curve.y2
                                )),
                        ),
                )
                .child(p.caption(p.l.t(es, en)))
                .child(
                    div()
                        .pt(px(8.0))
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap(px(12.0))
                        .child(track)
                        .child(play),
                );
            div()
                .p(px(12.0))
                .rounded(px(14.0))
                .bg(c.surface_0)
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(24.0))
                .child(plot)
                .child(info)
        });
        let stage = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .pb(px(8.0))
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(12.0))
                    .child(speed_ctl)
                    .child(play_all),
            )
            .children(rows);
        p.page(
            p.tr("Fundamentos", "Foundations"),
            p.tr("Movimiento", "Motion"),
            p.tr(
                "Movimiento solo como respuesta (hover, pulsación, apertura), nunca en reposo. Cada demo es una animación de una sola vez: al terminar no queda ningún frame programado.",
                "Motion only as a response (hover, press, opening), never at rest. Each demo is a one-shot animation: once it ends no frame stays scheduled.",
            ),
            vec![p.example(
                p.tr("Curvas", "Curves"),
                Some(p.tr(
                    "Curvas cúbicas de mk_theme::motion y duraciones FAST / BASE / SLOW.",
                    "Cubic curves from mk_theme::motion and FAST / BASE / SLOW durations.",
                )),
                stage,
                Some("motion"),
            )],
        )
    }
}
