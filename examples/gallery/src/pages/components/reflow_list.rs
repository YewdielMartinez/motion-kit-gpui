//! reflow-list page: `ReflowList` on a vertical list and on a horizontal strip of tabs.

use std::rc::Rc;

use gpui::{AnyElement, Context, SharedString, Window, div, prelude::*, px};
use mk_ui::{Badge, Button, ButtonSize, GhostButton, Icon, IconButton, ListRow, ReflowList};

use crate::app::Gallery;
use crate::pages::P;

struct ReflowPageState {
    next: u32,
    list: Vec<u32>,
    tabs: Vec<u32>,
}

impl Default for ReflowPageState {
    fn default() -> Self {
        Self {
            next: 6,
            list: vec![1, 2, 3, 4, 5],
            tabs: vec![1, 2, 3],
        }
    }
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = p.t;
    let (list, tabs) = {
        let st = g.state::<ReflowPageState>();
        (st.list.clone(), st.tabs.clone())
    };
    let act = |f: fn(&mut ReflowPageState)| {
        let this = p.this.clone();
        move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut gpui::App| {
            this.update(cx, |g, cx| {
                f(g.state::<ReflowPageState>());
                cx.notify();
            });
        }
    };

    let controls = p
        .row(8.0)
        .items_center()
        .child(
            Button::tonal("rf-add", &t, p.tr("Añadir arriba", "Add on top"))
                .size(ButtonSize::Sm)
                .on_click(act(|s| {
                    s.list.insert(0, s.next);
                    s.next += 1;
                })),
        )
        .child(
            Button::tonal(
                "rf-remove",
                &t,
                p.tr("Quitar el segundo", "Remove the second"),
            )
            .size(ButtonSize::Sm)
            .on_click(act(|s| {
                if s.list.len() > 1 {
                    s.list.remove(1);
                }
            })),
        )
        .child(
            Button::tonal("rf-reverse", &t, p.tr("Invertir", "Reverse"))
                .size(ButtonSize::Sm)
                .on_click(act(|s| s.list.reverse())),
        );

    // The closure owns the data the ghost of a removed row still has to show.
    let snapshot: Rc<Vec<u32>> = Rc::new(list.clone());
    let rows = ReflowList::new("rf-list").gap(px(2.0)).w(px(320.0)).render(
        list.iter().map(|n| SharedString::from(format!("row-{n}"))),
        move |ix, _key, _, _| {
            let n = snapshot[ix];
            ListRow::new(("rf-row", n as usize), &t)
                .title(format!("Fila {n}"))
                .meta("reflow")
                .into_any_element()
        },
    );

    let tabs_strip = ReflowList::new("rf-tabs")
        .horizontal()
        .gap(px(6.0))
        .flex_none_items()
        .render(
            tabs.iter().map(|n| SharedString::from(format!("tab-{n}"))),
            {
                let this = p.this.clone();
                let snapshot: Rc<Vec<u32>> = Rc::new(tabs.clone());
                move |ix, _key, _, _| {
                    let n = snapshot[ix];
                    let this = this.clone();
                    div()
                        .h(px(30.0))
                        .pl(px(12.0))
                        .pr(px(4.0))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .rounded(px(10.0))
                        .bg(t.colors.surface_2)
                        .text_size(px(13.0))
                        .text_color(t.colors.text)
                        .whitespace_nowrap()
                        .child(format!("Pestaña {n}"))
                        .child(
                            IconButton::new(format!("rf-tab-close-{n}"), &t, Icon::Close)
                                .size(22.0)
                                .passthrough(true)
                                .on_click(move |_, _, cx| {
                                    this.update(cx, |g, cx| {
                                        g.state::<ReflowPageState>().tabs.retain(|x| *x != n);
                                        cx.notify();
                                    });
                                }),
                        )
                        .into_any_element()
                }
            },
        );
    let tab_controls = p
        .row(8.0)
        .items_center()
        .child(
            GhostButton::new("rf-tab-add", &t, p.tr("Nueva pestaña", "New tab")).on_click(act(
                |s| {
                    s.tabs.push(s.next);
                    s.next += 1;
                },
            )),
        )
        .child(Badge::new(&t, format!("{}", tabs.len())).mono(true));

    p.section_page(
        p.tr(
            "ReflowList: añadir, quitar y reordenar con movimiento. Los elementos que se quedan se deslizan a su sitio, los nuevos crecen y los que se van se desvanecen donde estaban. En reposo no pide frames.",
            "ReflowList: add, remove and reorder with motion. Items that stay glide into place, new ones grow in and leaving ones fade out where they were. At rest it asks for no frames.",
        ),
        vec![
            p.example(
                p.tr("Lista vertical", "Vertical list"),
                Some(p.tr(
                    "La salida usa el closure del frame anterior: los datos quitados no tienen que seguir en tu modelo.",
                    "The exit uses the previous frame's closure: removed data does not have to stay in your model.",
                )),
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(controls)
                    .child(rows)
                    .into_any_element(),
                None,
            ),
            p.example(
                p.tr("Tira de pestañas horizontal", "Horizontal tab strip"),
                None,
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(tab_controls)
                    .child(tabs_strip)
                    .into_any_element(),
                None,
            ),
        ],
    )
}
