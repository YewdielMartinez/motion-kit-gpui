//! json_viewer page.

use std::collections::HashSet;

use gpui::{AnyElement, Context, Entity, SharedString, Window, div, prelude::*, px};
use mk_ui::json_viewer::JsonViewer;
use mk_ui::{Button, FieldSize, TextField};

use crate::app::Gallery;
use crate::pages::P;

pub struct JsonViewerPageState {
    expanded: HashSet<SharedString>,
    selected: Option<SharedString>,
    rev: u32,
    pub(crate) search: Option<Entity<TextField>>,
}

impl Default for JsonViewerPageState {
    fn default() -> Self {
        let mut expanded = HashSet::new();
        expanded.insert(SharedString::from("$"));
        expanded.insert(SharedString::from("$.theme"));
        expanded.insert(SharedString::from("$.tokens"));
        Self {
            expanded,
            selected: Some(SharedString::from("$.theme.accent")),
            rev: 0,
            search: None,
        }
    }
}

fn sample_json(rev: u32) -> String {
    let (version, mode, accent, surface, extra) = if rev.is_multiple_of(2) {
        ("0.1.0", "dark", "#00AAFF", "rgb(18, 22, 30)", "")
    } else {
        (
            "0.2.0",
            "oled",
            "#7C5CFF",
            "rgb(0, 0, 0)",
            ",\n    \"liveUpdated\": true",
        )
    };
    format!(
        r##"{{
  "name": "motion-kit-gpui",
  "version": "{version}",
  "ready": true,
  "theme": {{
    "mode": "{mode}",
    "accent": "{accent}",
    "surface": "{surface}",
    "reducedMotion": false{extra}
  }},
  "tokens": {{
    "radii": [8, 12, 16, 28],
    "durationsMs": [250, 450, 700],
    "deprecated": null
  }}
}}"##
    )
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let st = g.state::<JsonViewerPageState>();
    let search_tf = st
        .search
        .get_or_insert_with(|| {
            let tf = cx.new(|cx| {
                TextField::new(*t, cx)
                    .size(FieldSize::Md)
                    .placeholder(p.tr("Filtrar claves o valores…", "Filter keys or values…"))
            });
            cx.observe(&tf, |_, _, cx| cx.notify()).detach();
            tf
        })
        .clone();
    let query = search_tf.read(cx).text().to_string();
    let expanded = st.expanded.clone();
    let selected = st.selected.clone();
    let rev = st.rev;
    let json_text = sample_json(rev);
    let this_tog = p.this.clone();
    let this_sel = p.this.clone();
    let this_mut = p.this.clone();

    let viewer = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            div()
                .w_full()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(div().w(px(280.0_f32.min(p.width))).child(search_tf))
                .child(
                    Button::outlined("jv-mutate", t, p.tr("Actualizar valores", "Update values"))
                        .on_click(move |_, _, cx| {
                            this_mut.update(cx, |g, cx| {
                                let st = g.state::<JsonViewerPageState>();
                                st.rev = st.rev.wrapping_add(1);
                                cx.notify();
                            });
                        }),
                ),
        )
        .child(
            JsonViewer::parse("jv-demo", t, &json_text)
                .expanded(expanded)
                .selected(selected)
                .query(query)
                .on_toggle(move |path, open, _, cx| {
                    this_tog.update(cx, |g, cx| {
                        let st = g.state::<JsonViewerPageState>();
                        if open {
                            st.expanded.insert(path);
                        } else {
                            st.expanded.remove(&path);
                        }
                        cx.notify();
                    });
                })
                .on_select(move |path, _, cx| {
                    this_sel.update(cx, |g, cx| {
                        g.state::<JsonViewerPageState>().selected = Some(path);
                        cx.notify();
                    });
                }),
        );

    let invalid = JsonViewer::parse("jv-invalid", t, "{ \"broken\": true, ");

    p.section_page(
        p.tr(
            "Visor de JSON sin dependencias externas en Geist Mono con muestras de color inline (12×12 px), copia por fila y barra JSONPath inferior (más Ctrl+C), resaltado de búsqueda y destello de 450 ms al cambiar valores.",
            "Zero-dependency JSON viewer in Geist Mono with inline 12×12 px color swatches, per-row and JSONPath footer CopyButton (plus Ctrl+C), search highlighting, and a 450 ms flash on value updates.",
        ),
        vec![
            p.example(
                p.tr("Árbol JSON interactivo", "Interactive JSON tree"),
                None,
                viewer,
                Some("json-viewer"),
            ),
            p.example(
                p.tr("Error de análisis", "Parse error state"),
                None,
                invalid,
                None,
            ),
        ],
    )
}
