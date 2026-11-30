//! Fundamentos: colors, typography, spacing and radii (motion lives in `pages/motion/`).

use gpui::{AnyElement, FontWeight, IntoElement, Rgba, div, prelude::*, px};
use mk_theme::{Radius, Spacing, rgb};
use mk_ui::{CardTone, FocusCard, contrast};

use super::P;
use crate::app::{Gallery, hex, hex_of};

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
}
