//! Snippets of the `tree_view` page (compile-checked; see `snippets/mod.rs`).

use std::collections::HashSet;

use gpui::{Entity, SharedString, prelude::*, px};
use mk_icons::{FileIcon, Icon};
use mk_theme::Theme;
use mk_ui::tree_view::{TreeNode, TreeView, toggle_check_subtree};

use super::Settings;

fn tree_view(
    theme: &Theme,
    this: Entity<Settings>,
    expanded: HashSet<SharedString>,
    checked: HashSet<SharedString>,
) -> impl IntoElement {
    let this2 = this.clone();
    // [tree-view]
    let nodes = vec![TreeNode::new("src", "src").icon(Icon::Folder).children(vec![
        TreeNode::new("src/main.rs", "main.rs").file_icon(FileIcon::Rust),
    ])];
    let nodes_for_check = nodes.clone();
    TreeView::new("project-tree", theme, nodes)
        .h(px(220.0))
        .expanded(expanded)
        .checkable(true)
        .checked(checked)
        .on_toggle(move |_, _, _, cx| this.update(cx, |_, cx| cx.notify()))
        .on_check(move |id, _, _, cx| {
            let mut next = HashSet::new();
            toggle_check_subtree(&nodes_for_check, id.as_ref(), &mut next);
            this2.update(cx, |_, cx| cx.notify());
        })
    // [/]
}
