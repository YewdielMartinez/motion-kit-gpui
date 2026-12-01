//! Snippets of the `popover` page (compile-checked; see `snippets/mod.rs`).

use gpui::{Entity, prelude::*};
use mk_theme::Theme;
use mk_ui::{Icon, ListRow, Pill, Placement, Popover, SectionLabel};

use super::Settings;

fn popover(theme: &Theme, this: Entity<Settings>, open: bool) -> impl IntoElement {
    // [popover]
    let toggle = this.clone();
    Popover::new("layout", theme)
        .open(open)
        .placement(Placement::BottomStart)
        .sheet_when_narrow(true)
        .width(220.0)
        .on_dismiss(move |_, cx| {
            this.update(cx, |s, cx| {
                s.open = false;
                cx.notify();
            })
        })
        .trigger(
            Pill::new("layout-trigger", theme)
                .icon(Icon::Layout)
                .label("Disposición")
                .active(open)
                .on_click(move |_, _, cx| {
                    toggle.update(cx, |s, cx| {
                        s.open = !s.open;
                        cx.notify();
                    })
                }),
        )
        .child(SectionLabel::new(theme, "Presets"))
        .child(
            ListRow::new("compact", theme)
                .icon(Icon::Layout)
                .title("Compacta"),
        )
    // [/]
}
