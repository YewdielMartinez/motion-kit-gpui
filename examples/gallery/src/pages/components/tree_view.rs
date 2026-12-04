//! tree_view page.

use std::collections::HashSet;
use std::time::Instant;

use gpui::{AnyElement, Context, Entity, SharedString, Window, div, prelude::*, px};
use mk_icons::{FileIcon, Icon};
use mk_ui::tree_view::{CheckState, TreeNode, TreeView, flatten_tree, toggle_check_subtree};
use mk_ui::{Button, FieldSize, TextField, motion};

use crate::app::Gallery;
use crate::pages::P;

pub struct TreeViewPageState {
    expanded: HashSet<SharedString>,
    selected: Option<SharedString>,
    checked: HashSet<SharedString>,
    toggled_at: Option<Instant>,
    toggled_id: Option<SharedString>,
    pub(crate) search: Option<Entity<TextField>>,
}

impl Default for TreeViewPageState {
    fn default() -> Self {
        let mut expanded = HashSet::new();
        expanded.insert(SharedString::from("crates"));
        expanded.insert(SharedString::from("crates/mk_ui"));
        let mut checked = HashSet::new();
        checked.insert(SharedString::from("crates/mk_ui/lib.rs"));
        Self {
            expanded,
            selected: Some(SharedString::from("crates/mk_ui/tree_view.rs")),
            checked,
            toggled_at: None,
            toggled_id: None,
            search: None,
        }
    }
}

fn demo_nodes() -> Vec<TreeNode> {
    vec![
        TreeNode::new("crates", "crates")
            .icon(Icon::Folder)
            .badge("4")
            .children(vec![
                TreeNode::new("crates/mk_ui", "mk_ui")
                    .icon(Icon::Folder)
                    .children(vec![
                        TreeNode::new("crates/mk_ui/lib.rs", "lib.rs")
                            .file_icon(FileIcon::Rust)
                            .meta("6.4 KB"),
                        TreeNode::new("crates/mk_ui/tree_view.rs", "tree_view.rs")
                            .file_icon(FileIcon::Rust)
                            .meta("18.2 KB"),
                        TreeNode::new("crates/mk_ui/code_block.rs", "code_block.rs")
                            .file_icon(FileIcon::Rust)
                            .meta("9.1 KB"),
                    ]),
                TreeNode::new("crates/mk_theme", "mk_theme")
                    .icon(Icon::Folder)
                    .children(vec![
                        TreeNode::new("crates/mk_theme/tokens.rs", "tokens.rs")
                            .file_icon(FileIcon::Rust)
                            .meta("auto"),
                    ]),
            ]),
        TreeNode::new("docs", "docs")
            .icon(Icon::Folder)
            .children(vec![
                TreeNode::new("docs/plan.md", "plan-de-port.md")
                    .file_icon(FileIcon::Markdown)
                    .badge("guía"),
                TreeNode::new("docs/locked.md", "archivo.lock")
                    .file_icon(FileIcon::Lock)
                    .disabled(true),
            ]),
        TreeNode::new("Cargo.toml", "Cargo.toml")
            .file_icon(FileIcon::Config)
            .meta("workspace"),
    ]
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let c = t.colors;
    let nodes = demo_nodes();

    let st = g.state::<TreeViewPageState>();
    let search_tf = st
        .search
        .get_or_insert_with(|| {
            let tf = cx.new(|cx| {
                TextField::new(*t, cx)
                    .size(FieldSize::Md)
                    .placeholder(p.tr("Filtrar nodos…", "Filter nodes…"))
            });
            cx.observe(&tf, |_, _, cx| cx.notify()).detach();
            tf
        })
        .clone();
    let query = search_tf.read(cx).text().to_string();
    let expanded = st.expanded.clone();
    let selected = st.selected.clone();
    let checked = st.checked.clone();
    let toggled_at = st.toggled_at;
    let toggled_id = st.toggled_id.clone();

    let flat_count = flatten_tree(
        &nodes,
        &expanded,
        selected.as_deref().map(|s| &**s),
        &checked,
        &query,
    )
    .len();
    let checked_count = checked.len();

    let this_tog = p.this.clone();
    let this_sel = p.this.clone();
    let this_chk = p.this.clone();
    let nodes_for_chk = nodes.clone();

    let interactive = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(div().w(px(260.0_f32.min(p.width))).child(search_tf))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(p.caption(format!(
                            "{flat_count} {} · {checked_count} {}",
                            p.tr("visibles", "visible"),
                            p.tr("marcados", "checked"),
                        )))
                        .child(
                            Button::outlined("tv-reset", t, p.tr("Limpiar", "Clear")).on_click({
                                let this = p.this.clone();
                                move |_, _, cx| {
                                    this.update(cx, |g, cx| {
                                        g.state::<TreeViewPageState>().checked.clear();
                                        cx.notify();
                                    });
                                }
                            }),
                        ),
                ),
        )
        .child(
            TreeView::new("tv-demo", t, nodes.clone())
                .h(px(260.0))
                .expanded(expanded)
                .selected(selected)
                .checkable(true)
                .checked(checked)
                .query(query)
                .toggled_at(toggled_at, toggled_id)
                .on_toggle(move |id, open, _, cx| {
                    this_tog.update(cx, |g, cx| {
                        let st = g.state::<TreeViewPageState>();
                        if open {
                            st.expanded.insert(id.clone());
                        } else {
                            st.expanded.remove(&id);
                        }
                        st.toggled_at = Some(motion::now());
                        st.toggled_id = Some(id);
                        cx.notify();
                    });
                })
                .on_select(move |id, _, cx| {
                    this_sel.update(cx, |g, cx| {
                        g.state::<TreeViewPageState>().selected = Some(id);
                        cx.notify();
                    });
                })
                .on_check(move |id, _, _, cx| {
                    let nodes_ref = nodes_for_chk.clone();
                    this_chk.update(cx, |g, cx| {
                        let st = g.state::<TreeViewPageState>();
                        toggle_check_subtree(&nodes_ref, id.as_ref(), &mut st.checked);
                        cx.notify();
                    });
                }),
        );

    let mut focus_expanded = HashSet::new();
    focus_expanded.insert(SharedString::from("crates"));
    let focus_demo = p.row(16.0).child(
        p.cell(
            p.tr("Foco de teclado", "Keyboard focus"),
            div()
                .w(px(280.0))
                .bg(c.bg)
                .rounded(px(12.0))
                .p(px(4.0))
                .child(
                    TreeView::new("tv-focus", t, nodes)
                        .h(px(136.0))
                        .expanded(focus_expanded)
                        .selected(Some(SharedString::from("crates"))),
                ),
        ),
    );
    let _ = CheckState::Indeterminate;

    p.section_page(
        p.tr(
            "Árbol virtualizado sobre VirtualList con píldora deslizante de selección (300 ms), rama que crece (320 ms) y se pliega (240 ms, power2.in), filas que entran desde −6 px (300 ms, 25 ms por fila), chevron SWATCH de 300 ms, resaltado de coincidencias de búsqueda, casillas de tres estados (desmarcado/parcial/marcado) y teclado completo (flechas, Inicio/Fin, Enter/Espacio). Filas de 36 px como en el kit web.",
            "Virtualized tree built on VirtualList with a sliding selection pill (300 ms), branches that grow (320 ms) and fold (240 ms, power2.in), rows sliding in from −6 px (300 ms, 25 ms apart), a 300 ms SWATCH chevron, search match highlighting, 3-state checkboxes, and full keyboard navigation. 36 px rows as in the web kit.",
        ),
        vec![
            p.example(
                p.tr("Interactivo con filtro y 3 estados", "Interactive with search and 3-state checks"),
                None,
                interactive,
                Some("tree-view"),
            ),
            p.example(
                p.tr("Estados", "States"),
                None,
                focus_demo,
                None,
            ),
        ],
    )
}
