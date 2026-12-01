//! popover page.

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::{Button, Icon, IconButton, ListRow, Pill, Placement, Popover, SectionLabel};

use super::click;
use crate::app::Gallery;
use crate::pages::P;

#[derive(Default)]
struct PopoverPageState {
    preset: usize,
    top_open: bool,
    sheet_open: bool,
    edge_open: bool,
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let d = &g.demo;
    let popover_open = d.popover_open;
    let popover_end_open = d.popover_end_open;
    let st = g.state::<PopoverPageState>();
    let preset_ix = st.preset;
    let top_open = st.top_open;
    let sheet_open = st.sheet_open;
    let edge_open = st.edge_open;

    let presets = [
        p.tr("Compacta", "Compact"),
        p.tr("Cómoda", "Comfortable"),
        p.tr("Amplia", "Spacious"),
    ];
    let start = Popover::new("pop-start", t)
        .open(popover_open)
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
                .active(popover_open)
                .on_click(click(&p.this, |d| {
                    d.popover_open = !d.popover_open;
                    d.popover_end_open = false;
                })),
        )
        .child(SectionLabel::new(t, "Presets"))
        .children(presets.into_iter().enumerate().map(|(i, label)| {
            let this = p.this.clone();
            ListRow::new(("pop-row", i), t)
                .icon(Icon::Layout)
                .title(label)
                .selected(i == preset_ix)
                .on_click(move |_, _, cx| {
                    this.update(cx, |g, cx| {
                        g.state::<PopoverPageState>().preset = i;
                        g.demo.popover_open = false;
                        cx.notify();
                    });
                })
        }));

    let end = Popover::new("pop-end", t)
        .open(popover_end_open)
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
                .active(popover_end_open)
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
                .on_click(click(&p.this, |d| d.popover_end_open = false)),
        )
        .child(
            ListRow::new("pop-e1", t)
                .icon(Icon::Archive)
                .title(p.tr("Archivar", "Archive"))
                .on_click(click(&p.this, |d| d.popover_end_open = false)),
        )
        .child(
            ListRow::new("pop-e2", t)
                .icon(Icon::Trash)
                .title(p.tr("Eliminar", "Delete"))
                .on_click(click(&p.this, |d| d.popover_end_open = false)),
        );

    let stage = div()
        .h(px(220.0))
        .flex()
        .flex_row()
        .items_start()
        .justify_between()
        .child(start)
        .child(end);

    let top = Popover::new("pop-top", t)
        .open(top_open)
        .placement(Placement::TopStart)
        .width(220.0)
        .on_dismiss({
            let this = p.this.clone();
            move |_, cx| {
                this.update(cx, |g, cx| {
                    g.state::<PopoverPageState>().top_open = false;
                    cx.notify();
                });
            }
        })
        .trigger(
            Button::tonal(
                "pop-top-trigger",
                t,
                p.tr("Arriba (TopStart)", "Above (TopStart)"),
            )
            .on_click({
                let this = p.this.clone();
                move |_, _, cx| {
                    this.update(cx, |g, cx| {
                        let s = g.state::<PopoverPageState>();
                        s.top_open = !s.top_open;
                        s.sheet_open = false;
                        s.edge_open = false;
                        cx.notify();
                    });
                }
            }),
        )
        .child(SectionLabel::new(
            t,
            p.tr("Origen físico", "Physical origin"),
        ))
        .child(
            ListRow::new("pop-top-r0", t)
                .icon(Icon::Star)
                .title(p.tr("Crece desde el disparador", "Morphs from trigger"))
                .on_click({
                    let this = p.this.clone();
                    move |_, _, cx| {
                        this.update(cx, |g, cx| {
                            g.state::<PopoverPageState>().top_open = false;
                            cx.notify();
                        });
                    }
                }),
        );

    let narrow = Popover::new("pop-sheet", t)
        .open(sheet_open)
        .placement(Placement::BottomStart)
        .sheet_when_narrow(true)
        .width(240.0)
        .on_dismiss({
            let this = p.this.clone();
            move |_, cx| {
                this.update(cx, |g, cx| {
                    g.state::<PopoverPageState>().sheet_open = false;
                    cx.notify();
                });
            }
        })
        .trigger(
            Button::tonal(
                "pop-sheet-trigger",
                t,
                p.tr("Hoja si < 720 px", "Sheet under 720 px"),
            )
            .on_click({
                let this = p.this.clone();
                move |_, _, cx| {
                    this.update(cx, |g, cx| {
                        let s = g.state::<PopoverPageState>();
                        s.sheet_open = !s.sheet_open;
                        s.top_open = false;
                        s.edge_open = false;
                        cx.notify();
                    });
                }
            }),
        )
        .child(SectionLabel::new(
            t,
            p.tr("Adaptativo (< 720 px)", "Responsive (< 720 px)"),
        ))
        .child(
            ListRow::new("pop-sheet-r0", t)
                .icon(Icon::Layout)
                .title(p.tr("Hoja inferior con scrim", "Bottom sheet with scrim"))
                .on_click({
                    let this = p.this.clone();
                    move |_, _, cx| {
                        this.update(cx, |g, cx| {
                            g.state::<PopoverPageState>().sheet_open = false;
                            cx.notify();
                        });
                    }
                }),
        );

    let edge = Popover::new("pop-edge", t)
        .open(edge_open)
        .placement(Placement::BottomStart)
        .width(220.0)
        .on_dismiss({
            let this = p.this.clone();
            move |_, cx| {
                this.update(cx, |g, cx| {
                    g.state::<PopoverPageState>().edge_open = false;
                    cx.notify();
                });
            }
        })
        .trigger(
            Button::tonal("pop-edge-trigger", t, p.tr("Borde / recorte", "Edge clamp")).on_click({
                let this = p.this.clone();
                move |_, _, cx| {
                    this.update(cx, |g, cx| {
                        let s = g.state::<PopoverPageState>();
                        s.edge_open = !s.edge_open;
                        s.top_open = false;
                        s.sheet_open = false;
                        cx.notify();
                    });
                }
            }),
        )
        .child(SectionLabel::new(t, "Positioner"))
        .child(
            ListRow::new("pop-edge-r0", t)
                .icon(Icon::Check)
                .title(p.tr(
                    "Volteo y recorte al viewport",
                    "Flips and clamps to viewport",
                ))
                .on_click({
                    let this = p.this.clone();
                    move |_, _, cx| {
                        this.update(cx, |g, cx| {
                            g.state::<PopoverPageState>().edge_open = false;
                            cx.notify();
                        });
                    }
                }),
        );

    let variants_stage = div()
        .h(px(140.0))
        .flex()
        .flex_row()
        .items_end()
        .justify_between()
        .child(
            div()
                .flex()
                .flex_row()
                .gap(px(12.0))
                .child(top)
                .child(narrow),
        )
        .child(edge);

    p.section_page(
        p.tr(
            "Superficie flotante anclada con morph de origen físico (320 / 240 ms), radio 16 px, sombra y borde outline_soft de 1 px. Se voltea y recorta al viewport automáticamente; se cierra con Esc (devolviendo el foco si estaba dentro) o clic fuera, y en ventanas de menos de 720 px puede abrirse como hoja inferior.",
            "Floating surface anchored with a physical-origin morph (320 / 240 ms), 16 px radius, shadow, and 1 px outline_soft border. Automatically flips and clamps inside the viewport; Esc (restoring focus when inside) or an outside click closes it, and under 720 px windows it can open as a bottom sheet.",
        ),
        vec![
            p.example(
                p.tr("BottomStart y BottomEnd", "BottomStart and BottomEnd"),
                Some(p.tr("Haz clic en los disparadores.", "Click the triggers.")),
                stage,
                Some("popover"),
            ),
            p.example(
                p.tr(
                    "TopStart, hoja estrecha y volteo",
                    "TopStart, narrow sheet, and flip/clamp",
                ),
                Some(p.tr(
                    "Estrecha la ventana por debajo de 720 px para probar la hoja inferior.",
                    "Resize the window below 720 px to test the bottom sheet.",
                )),
                variants_stage,
                None,
            ),
        ],
    )
}

/// `--open`: the first popover.
pub fn open(g: &mut Gallery, _window: &mut Window, _cx: &mut Context<Gallery>) {
    g.demo.popover_open = true;
}
