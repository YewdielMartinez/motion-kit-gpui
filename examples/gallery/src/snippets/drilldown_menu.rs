//! Snippets of the `drilldown-menu` page (compile-checked; see `snippets/mod.rs`).

use gpui::{Context, Entity, IntoElement, Render, SharedString, Window, div};
use mk_theme::Theme;
use mk_ui::{DrilldownItem, DrilldownMenu};

struct DrilldownSnippetState {
    path: Vec<SharedString>,
}

impl Render for DrilldownSnippetState {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

fn drilldown_menu(
    theme: &Theme,
    this: Entity<DrilldownSnippetState>,
    path: Vec<SharedString>,
) -> impl IntoElement {
    // [drilldown-menu]
    DrilldownMenu::new("workspace-actions", theme)
        .label("Workspace actions")
        .items([
            DrilldownItem::new("project", "Project").children([
                DrilldownItem::new("share", "Share").children([
                    DrilldownItem::new("link", "Copy link"),
                    DrilldownItem::new("invite", "Invite people").disabled(true),
                ]),
            ]),
            DrilldownItem::new("help", "Help"),
        ])
        .path(path)
        .on_path_change(move |next, _, cx| {
            this.update(cx, |s, cx| {
                s.path = next.to_vec();
                cx.notify();
            });
        })
        .on_select(|item, path, _, _| println!("{} {path:?}", item.label))
    // [/]
}
