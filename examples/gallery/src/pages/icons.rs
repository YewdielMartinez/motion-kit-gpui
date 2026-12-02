//! Iconos: every `Icon` (in Pixel 16×16 or Stroke 24 px) and `FileIcon`, searchable; a click
//! copies `Icon::Name`.

use std::sync::OnceLock;

use gpui::{AnyElement, Context, FontWeight, IntoElement, div, prelude::*, px};
use mk_icons::{FileIcon, IconSet, file_icon, icon_in};
use mk_ui::{CardTone, EmptyState, FocusCard, Icon, SegmentedControl};

use super::P;
use crate::app::Gallery;
use crate::i18n::Lang;

#[derive(Default)]
struct IconsPageState {
    set: IconSet,
}

fn lead_text(lang: Lang) -> &'static str {
    static ES: OnceLock<String> = OnceLock::new();
    static EN: OnceLock<String> = OnceLock::new();
    match lang {
        Lang::Es => ES
            .get_or_init(|| {
                format!(
                    "{} iconos de interfaz (pixel art 16×16 y trazo web 24 px) y {} de tipo de archivo. Haz clic en uno para copiar su nombre (Icon::Search).",
                    Icon::ALL.len(),
                    FileIcon::ALL.len(),
                )
            })
            .as_str(),
        Lang::En => EN
            .get_or_init(|| {
                format!(
                    "{} UI icons (16×16 pixel art and 24 px web stroke) and {} file-type icons. Click one to copy its name (Icon::Search).",
                    Icon::ALL.len(),
                    FileIcon::ALL.len(),
                )
            })
            .as_str(),
    }
}

/// What a tile draws.
#[derive(Clone, Copy)]
enum Glyph {
    Ui(Icon),
    File(FileIcon),
}

impl Glyph {
    fn code(self) -> String {
        match self {
            Glyph::Ui(i) => format!("Icon::{i:?}"),
            Glyph::File(f) => format!("FileIcon::{f:?}"),
        }
    }

    fn short(self) -> String {
        match self {
            Glyph::Ui(i) => format!("{i:?}"),
            Glyph::File(f) => format!("{f:?}"),
        }
    }

    fn stem(self) -> &'static str {
        match self {
            Glyph::Ui(i) => i.name(),
            Glyph::File(f) => f.name(),
        }
    }

    fn matches(self, q: &str) -> bool {
        q.is_empty()
            || self.short().to_lowercase().contains(q)
            || self.stem().contains(q)
            || self.code().to_lowercase().contains(q)
    }
}

impl Gallery {
    fn icon_tile(&self, p: &P, set: IconSet, g: Glyph, w: f32) -> AnyElement {
        let c = p.t.colors;
        let code = g.code();
        // 2x the 16 px grid, snapped to whole device pixels so every rect stays crisp.
        let device = (32.0 * p.scale / 16.0).round().max(1.0) * 16.0;
        let pixel_size = device / p.scale;
        let glyph = match g {
            Glyph::Ui(i) => {
                let size = match set {
                    IconSet::Pixel => pixel_size,
                    IconSet::Stroke => 24.0,
                };
                icon_in(set, i, size, c.text).into_any_element()
            }
            Glyph::File(f) => file_icon(f, pixel_size, c.text).into_any_element(),
        };
        let copied = p
            .copied
            .as_ref()
            .is_some_and(|k| k.as_ref() == code.as_str());
        FocusCard::new(format!("icon-{}", g.stem()), &p.t)
            .tone(CardTone::High)
            .radius(12.0)
            .active(copied)
            .on_click(Gallery::copy_on_click(&p.this, code.clone(), code))
            .w(px(w))
            .h(px(104.0))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(10.0))
            .child(glyph)
            .child(
                div()
                    .w_full()
                    .px(px(8.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(1.0))
                    .child(
                        div()
                            .max_w_full()
                            .text_size(px(12.0))
                            .font_weight(FontWeight::MEDIUM)
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(g.short()),
                    )
                    .child(
                        div()
                            .max_w_full()
                            .text_size(px(11.0))
                            .text_color(c.muted)
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(g.stem()),
                    ),
            )
            .into_any_element()
    }

    pub fn page_icons(&mut self, p: &P, cx: &mut Context<Self>) -> AnyElement {
        let c = p.t.colors;
        let set = self.state::<IconsPageState>().set;
        let query = self.demo.icon_search.read(cx).text().trim().to_lowercase();
        let inner = p.width - 48.0;
        let (_, w) = Self::grid(inner, 112.0, 10.0);
        let ui: Vec<Glyph> = Icon::ALL
            .into_iter()
            .map(Glyph::Ui)
            .filter(|g| g.matches(&query))
            .collect();
        let files: Vec<Glyph> = FileIcon::ALL
            .into_iter()
            .map(Glyph::File)
            .filter(|g| g.matches(&query))
            .collect();
        let grid = |items: &[Glyph]| {
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(px(10.0))
                .children(items.iter().map(|g| self.icon_tile(p, set, *g, w)))
        };

        let this = p.this.clone();
        let style_picker = SegmentedControl::new(
            "icons-style",
            &p.t,
            [
                p.tr("Pixel 16×16", "Pixel 16×16"),
                p.tr("Trazo web 24 px", "Web stroke 24 px"),
            ],
        )
        .compact(true)
        .selected(match set {
            IconSet::Pixel => 0,
            IconSet::Stroke => 1,
        })
        .on_change(move |ix, _, cx| {
            this.update(cx, |g, cx| {
                g.state::<IconsPageState>().set = if ix == 0 {
                    IconSet::Pixel
                } else {
                    IconSet::Stroke
                };
                cx.notify();
            });
        });

        let search = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(16.0))
            .child(
                div()
                    .w(px(320.0_f32.min(p.width)))
                    .child(self.demo.icon_search.clone()),
            )
            .child(style_picker)
            .child(
                p.caption(format!(
                    "{} / {} {}",
                    ui.len() + files.len(),
                    Icon::ALL.len() + FileIcon::ALL.len(),
                    p.tr("iconos", "icons")
                ))
                .whitespace_nowrap(),
            );

        let mut blocks = vec![search.into_any_element()];
        if ui.is_empty() && files.is_empty() {
            blocks.push(
                div()
                    .rounded(px(16.0))
                    .bg(c.surface_1)
                    .child(
                        EmptyState::new(&p.t, p.tr("Ningún icono coincide", "No icon matches"))
                            .icon(Icon::Search)
                            .body(p.tr(
                                "Prueba con «git», «folder» o «arrow».",
                                "Try “git”, “folder” or “arrow”.",
                            )),
                    )
                    .into_any_element(),
            );
        }
        if !ui.is_empty() {
            let icon_note = match set {
                IconSet::Pixel => p.tr(
                    "Rejilla de 16 × 16 con rects de 1 px y crispEdges, dibujados aquí a 2×. Se tiñen con text_color.",
                    "16 × 16 grid of 1 px rects with crispEdges, drawn here at 2×. Tinted through text_color.",
                ),
                IconSet::Stroke => p.tr(
                    "Trazos vectoriales de 24 × 24 (1.75 px) con esquinas redondeadas. Se tiñen con text_color.",
                    "24 × 24 vector strokes (1.75 px) with rounded caps. Tinted through text_color.",
                ),
            };
            blocks.push(p.example("Icon", Some(icon_note), grid(&ui), Some("icons")));
        }
        if !files.is_empty() {
            blocks.push(p.example(
                "FileIcon",
                Some(p.tr(
                    "Elegido por nombre de archivo: FileIcon::for_name(\"main.rs\") → FileIcon::Rust.",
                    "Picked by file name: FileIcon::for_name(\"main.rs\") → FileIcon::Rust.",
                )),
                grid(&files),
                None,
            ));
        }
        p.page(p.tr("Iconos", "Icons"), "mk_icons", lead_text(p.l), blocks)
    }
}
