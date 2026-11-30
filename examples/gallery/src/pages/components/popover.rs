//! popover page.

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::{Icon, IconButton, ListRow, Pill, Placement, Popover, SectionLabel};

use super::{click, noop};
use crate::app::Gallery;
use crate::pages::P;

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let d = &g.demo;
    let presets = [
        p.tr("Compacta", "Compact"),
        p.tr("Cómoda", "Comfortable"),
        p.tr("Amplia", "Spacious"),
    ];
    let start = Popover::new("pop-start", t)
        .open(d.popover_open)
        .placement(Placement::BottomStart)
        .width(220.0)
        .on_dismiss({
            let this = p.this.clone();
            move |_, cx| {
                this.update(cx, |g, cx| {
                    g.demo.popover_open = false;
                    cx.notify();
                })
            }
        })
        .trigger(
            Pill::new("pop-start-trigger", t)
                .icon(Icon::Layout)
                .label(p.tr("Disposición", "Layout"))
                .active(d.popover_open)
                .on_click(click(&p.this, |d| {
                    d.popover_open = !d.popover_open;
                    d.popover_end_open = false;
                })),
        )
        .child(SectionLabel::new(t, "Presets"))
        .children(presets.into_iter().enumerate().map(|(i, label)| {
            ListRow::new(("pop-row", i), t)
                .icon(Icon::Layout)
                .title(label)
                .selected(i == 1)
                .on_click(click(&p.this, |d| d.popover_open = false))
        }));
    let end = Popover::new("pop-end", t)
        .open(d.popover_end_open)
        .placement(Placement::BottomEnd)
        .width(240.0)
        .on_dismiss({
            let this = p.this.clone();
            move |_, cx| {
                this.update(cx, |g, cx| {
                    g.demo.popover_end_open = false;
                    cx.notify();
                })
            }
        })
        .trigger(
            IconButton::new("pop-end-trigger", t, Icon::Dots)
                .active(d.popover_end_open)
                .tooltip(p.tr("Más", "More"))
                .on_click(click(&p.this, |d| {
                    d.popover_end_open = !d.popover_end_open;
                    d.popover_open = false;
                })),
        )
        .child(
            ListRow::new("pop-e0", t)
                .icon(Icon::Copy)
                .title(p.tr("Duplicar", "Duplicate"))
                .on_click(noop),
        )
        .child(
            ListRow::new("pop-e1", t)
                .icon(Icon::Archive)
                .title(p.tr("Archivar", "Archive"))
                .on_click(noop),
        )
        .child(
            ListRow::new("pop-e2", t)
                .icon(Icon::Trash)
                .title(p.tr("Eliminar", "Delete"))
                .on_click(noop),
        );
    let stage = div()
        .h(px(220.0))
        .flex()
        .flex_row()
        .items_start()
        .justify_between()
        .child(start)
        .child(end);
    p.section_page(
        p.tr(
            "Superficie flotante anclada a un disparador: el único sitio con borde (outline_soft de 1 px). Se cierra con Esc o con un clic fuera; en ventanas de menos de 720 px puede abrirse como hoja.",
            "Floating surface anchored to a trigger: the only place with a border (1 px outline_soft). Esc or a click outside closes it; under 720 px windows it can open as a sheet.",
        ),
        vec![p.example(
            p.tr("BottomStart y BottomEnd", "BottomStart and BottomEnd"),
            Some(p.tr("Haz clic en los disparadores.", "Click the triggers.")),
            stage,
            Some("popover"),
        )],
    )
}

/// `--open`: the first popover.
pub fn open(g: &mut Gallery, _window: &mut Window, _cx: &mut Context<Gallery>) {
    g.demo.popover_open = true;
}
