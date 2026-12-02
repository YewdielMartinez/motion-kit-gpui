//! json_viewer page.

use std::collections::HashSet;

use gpui::{AnyElement, Context, Entity, SharedString, Window, div, prelude::*, px};
use mk_ui::json_viewer::JsonViewer;
use mk_ui::{FieldSize, TextField};

use crate::app::Gallery;
use crate::pages::P;

pub struct JsonViewerPageState {
    expanded: HashSet<SharedString>,
    selected: Option<SharedString>,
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
            search: None,
        }
    }
}

const SAMPLE_JSON: &str = r##"{
  "name": "motion-kit-gpui",
  "version": "0.1.0",
  "ready": true,
  "theme": {
    "mode": "dark",
    "accent": "#00AAFF",
    "focusRing": "#00AAFF",
    "reducedMotion": false
  },
  "tokens": {
    "radii": [8, 12, 16, 28],
    "durationsMs": [250, 450, 700],
    "deprecated": null
  }
}"##;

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
    let this_tog = p.this.clone();
    let this_sel = p.this.clone();

    let viewer = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(div().w(px(280.0_f32.min(p.width))).child(search_tf))
        .child(
            JsonViewer::parse("jv-demo", t, SAMPLE_JSON)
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
            "Visor de JSON sin dependencias externas, en tipografía Geist Mono con coloreado semántico por tipo (string, número, booleano, null), búsqueda y copia con CopyButton.",
            "Zero-dependency JSON viewer in Geist Mono with semantic type coloring (string, number, boolean, null), search, and one-click CopyButton.",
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
