//! file_explorer page.

use std::collections::HashSet;

use gpui::{AnyElement, Context, SharedString, Window, div, prelude::*, px};
use mk_ui::file_explorer::{
    FileChange, FileEntry, FileExplorer, FileSortDir, FileSortKey, FileViewMode,
};
use mk_ui::{Button, ButtonSize};

use crate::app::Gallery;
use crate::pages::P;

pub struct FileExplorerPageState {
    entries: Vec<FileEntry>,
    expanded: HashSet<SharedString>,
    selection: Vec<SharedString>,
    current_dir: SharedString,
    mode: FileViewMode,
    sort_key: FileSortKey,
    sort_dir: FileSortDir,
    last_event: Option<SharedString>,
}

fn demo_entries() -> Vec<FileEntry> {
    vec![
        FileEntry::dir("docs", "Documentos")
            .modified("2026-11-20")
            .children(vec![
                FileEntry::dir("docs/facturas", "Facturas")
                    .modified("2026-11-18")
                    .children(vec![
                        FileEntry::file("docs/facturas/octubre.pdf", "octubre.pdf")
                            .size_bytes(94_200)
                            .modified("2026-10-31"),
                    ]),
                FileEntry::file("docs/cv.pdf", "Currículum.pdf")
                    .size_bytes(184_320)
                    .modified("2026-10-02"),
                FileEntry::file("docs/Foto 2.png", "Foto 2.png")
                    .size_bytes(420_000)
                    .modified("2026-11-04"),
                FileEntry::file("docs/Foto 10.png", "Foto 10.png")
                    .size_bytes(312_000)
                    .modified("2026-11-01"),
            ]),
        FileEntry::dir("crates", "crates")
            .modified("2026-11-28")
            .children(vec![
                FileEntry::dir("crates/mk_ui", "mk_ui")
                    .modified("2026-11-28")
                    .children(vec![
                        FileEntry::file("crates/mk_ui/lib.rs", "lib.rs")
                            .size("6.4 KB")
                            .modified("2026-11-28"),
                        FileEntry::file("crates/mk_ui/Cargo.toml", "Cargo.toml")
                            .size("1.1 KB")
                            .modified("2026-11-25"),
                        FileEntry::file("crates/mk_ui/tokens.json", "tokens.json")
                            .size("24 KB")
                            .modified("2026-11-24"),
                    ]),
                FileEntry::dir("crates/mk_icons", "mk_icons")
                    .modified("2026-11-26")
                    .children(vec![
                        FileEntry::file("crates/mk_icons/icon.rs", "icon.rs")
                            .size("8.3 KB")
                            .modified("2026-11-26"),
                    ]),
            ]),
        FileEntry::file("README.md", "README.md")
            .size("4.0 KB")
            .modified("2026-11-22"),
        FileEntry::file("presupuesto.xlsx", "presupuesto.xlsx")
            .size("48 KB")
            .modified("2026-11-15"),
    ]
}

impl Default for FileExplorerPageState {
    fn default() -> Self {
        let mut expanded = HashSet::new();
        expanded.insert(SharedString::from("crates"));
        expanded.insert(SharedString::from("crates/mk_ui"));
        Self {
            entries: demo_entries(),
            expanded,
            selection: vec![SharedString::from("crates/mk_ui/lib.rs")],
            current_dir: SharedString::from("crates/mk_ui"),
            mode: FileViewMode::List,
            sort_key: FileSortKey::Name,
            sort_dir: FileSortDir::Asc,
            last_event: None,
        }
    }
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let st = g.state::<FileExplorerPageState>();
    let entries = st.entries.clone();
    let expanded = st.expanded.clone();
    let selection = st.selection.clone();
    let current_dir = st.current_dir.clone();
    let mode = st.mode;
    let sort_key = st.sort_key;
    let sort_dir = st.sort_dir;
    let last_event = st.last_event.clone();

    let this_sel = p.this.clone();
    let this_nav = p.this.clone();
    let this_open = p.this.clone();
    let this_tog = p.this.clone();
    let this_mode = p.this.clone();
    let this_sort = p.this.clone();
    let this_chg = p.this.clone();
    let this_reset = p.this.clone();

    let top_info = div()
        .w_full()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .child(p.caption(last_event.unwrap_or_else(|| {
            p.tr(
                "Doble clic o Intro entra en carpetas; F2 renombra, Supr elimina, Ctrl+X / Ctrl+V mueve.",
                "Double-click or Enter opens folders; F2 renames, Delete removes, Ctrl+X / Ctrl+V moves.",
            )
            .into()
        })))
        .child(
            Button::outlined("fe-reset", t, p.tr("Restablecer", "Reset"))
                .size(ButtonSize::Sm)
                .on_click(move |_, _, cx| {
                    this_reset.update(cx, |g, cx| {
                        *g.state::<FileExplorerPageState>() = FileExplorerPageState::default();
                        cx.notify();
                    });
                }),
        );

    let explorer = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(top_info)
        .child(
            FileExplorer::new("fe-demo", t, entries)
                .h(px(340.0))
                .root_label(p.tr("Mi unidad", "My Drive"))
                .expanded(expanded)
                .selection(selection)
                .current_dir(Some(current_dir))
                .view_mode(mode)
                .sort(sort_key, sort_dir)
                .on_selection_change(move |sel, _, cx| {
                    this_sel.update(cx, |g, cx| {
                        g.state::<FileExplorerPageState>().selection = sel;
                        cx.notify();
                    });
                })
                .on_navigate(move |dir, _, cx| {
                    this_nav.update(cx, |g, cx| {
                        let st = g.state::<FileExplorerPageState>();
                        st.current_dir = dir.clone();
                        st.selection.clear();
                        if !dir.is_empty() {
                            st.expanded.insert(dir.clone());
                        }
                        st.last_event = Some(SharedString::from(format!(
                            "Carpeta: {}",
                            if dir.is_empty() { "/" } else { dir.as_ref() }
                        )));
                        cx.notify();
                    });
                })
                .on_open(move |entry, _, cx| {
                    this_open.update(cx, |g, cx| {
                        g.state::<FileExplorerPageState>().last_event =
                            Some(SharedString::from(format!("Abierto: {}", entry.name)));
                        cx.notify();
                    });
                })
                .on_toggle(move |path, open, _, cx| {
                    this_tog.update(cx, |g, cx| {
                        let st = g.state::<FileExplorerPageState>();
                        if open {
                            st.expanded.insert(path);
                        } else {
                            st.expanded.remove(&path);
                        }
                        cx.notify();
                    });
                })
                .on_view_mode(move |m, _, cx| {
                    this_mode.update(cx, |g, cx| {
                        g.state::<FileExplorerPageState>().mode = m;
                        cx.notify();
                    });
                })
                .on_sort(move |key, dir, _, cx| {
                    this_sort.update(cx, |g, cx| {
                        let st = g.state::<FileExplorerPageState>();
                        st.sort_key = key;
                        st.sort_dir = dir;
                        cx.notify();
                    });
                })
                .on_change(move |change, _, cx| {
                    this_chg.update(cx, |g, cx| {
                        let st = g.state::<FileExplorerPageState>();
                        st.entries = change.entries().to_vec();
                        st.last_event = Some(match change {
                            FileChange::Create { path, .. } => {
                                SharedString::from(format!("Creada: {path}"))
                            }
                            FileChange::Rename { name, .. } => {
                                SharedString::from(format!("Renombrado a: {name}"))
                            }
                            FileChange::Delete { paths, .. } => {
                                SharedString::from(format!("Eliminados: {}", paths.len()))
                            }
                            FileChange::Move { paths, to, .. } => {
                                SharedString::from(format!("Movidos {} a {to}", paths.len()))
                            }
                        });
                        cx.notify();
                    });
                }),
        );

    p.section_page(
        p.tr(
            "Explorador de dos paneles como el web: empuje direccional entre carpetas (340 ms), Reflow FLIP al ordenar y en cada cambio con entrada Pop, vuelo de iconos Lista ↔ Cuadrícula con fundido de textos, escala 0,97 → 1 en el clic nuevo, encogido de 220 ms al eliminar, renombrado en su sitio con sacudida, arrastre con tarjeta inclinada por la velocidad y pulso + salto del icono en la carpeta destino. Teclado: flechas, Espacio, Ctrl+A, escribir para saltar.",
            "Dual-pane file explorer matching the web: directional folder push-slide (340 ms), FLIP Reflow on sorting and every change with a Pop entrance, List ↔ Grid icon flight with text fade, 0.97 → 1 scale on a fresh click, 220 ms shrink-out delete, in-place rename with shake validation, velocity-tilted drag card, and ring pulse + icon pop on the drop folder. Keyboard: arrows, Space, Ctrl+A, type to jump.",
        ),
        vec![p.example(
            p.tr("Explorador interactivo", "Interactive explorer"),
            None,
            explorer,
            Some("file-explorer"),
        )],
    )
}
