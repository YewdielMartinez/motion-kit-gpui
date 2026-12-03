//! drawer page.

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::{Button, Drawer, DrawerSide, DrawerSize, SegmentedControl, Toggle};

use crate::app::Gallery;
use crate::pages::P;

pub struct DrawerPageState {
    open: bool,
    side: DrawerSide,
    size_ix: usize,
    dividers: bool,
}

impl Default for DrawerPageState {
    fn default() -> Self {
        Self {
            open: false,
            side: DrawerSide::Right,
            size_ix: 1,
            dividers: true,
        }
    }
}

const SIZES: [DrawerSize; 3] = [DrawerSize::Sm, DrawerSize::Md, DrawerSize::Lg];

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let c = t.colors;
    let (open, side, size_ix, dividers) = {
        let st = g.state::<DrawerPageState>();
        (st.open, st.side, st.size_ix, st.dividers)
    };
    let size = SIZES[size_ix.min(SIZES.len() - 1)];

    let side_btn = |id: &'static str, label: &'static str, target: DrawerSide| {
        let this = p.this.clone();
        Button::tonal(id, t, label).on_click(move |_, _, cx| {
            this.update(cx, |g, cx| {
                let st = g.state::<DrawerPageState>();
                st.side = target;
                st.open = true;
                cx.notify();
            });
        })
    };

    let this_size = p.this.clone();
    let size_picker = SegmentedControl::new("drw-size-seg", t, ["Sm", "Md", "Lg"])
        .compact(true)
        .selected(size_ix)
        .on_change(move |ix, _, cx| {
            this_size.update(cx, |g, cx| {
                g.state::<DrawerPageState>().size_ix = ix;
                cx.notify();
            });
        });

    let this_div = p.this.clone();
    let div_toggle = Toggle::new("drw-div-tg", t)
        .on(dividers)
        .on_change(move |on, _, cx| {
            this_div.update(cx, |g, cx| {
                g.state::<DrawerPageState>().dividers = on;
                cx.notify();
            });
        });

    let controls = div()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(
            p.row(12.0)
                .child(side_btn(
                    "drw-open-left",
                    p.tr("Izquierda", "Left"),
                    DrawerSide::Left,
                ))
                .child(side_btn(
                    "drw-open-right",
                    p.tr("Derecha", "Right"),
                    DrawerSide::Right,
                ))
                .child(side_btn(
                    "drw-open-bottom",
                    p.tr("Abajo", "Bottom"),
                    DrawerSide::Bottom,
                )),
        )
        .child(
            p.row(20.0)
                .items_center()
                .child(p.cell(p.tr("Tamaño", "Size"), size_picker))
                .child(p.cell(p.tr("Divisores", "Dividers"), div_toggle)),
        );

    let this_close = p.this.clone();
    let this_done = p.this.clone();
    let drawer = Drawer::new("gallery-drawer", t)
        .open(open)
        .side(side)
        .size(size)
        .dividers(dividers)
        .title(p.tr("Panel de filtros", "Filter panel"))
        .description(p.tr(
            "Entra desde su borde con SHEET (560 ms); los paneles laterales cierran con power3.in (448 ms) y Bottom con SHEET (560 ms).",
            "Slides in from its edge with SHEET (560 ms); side panels exit with power3.in (448 ms) and Bottom exits with SHEET (560 ms).",
        ))
        .on_close(move |_, cx| {
            this_close.update(cx, |g, cx| {
                g.state::<DrawerPageState>().open = false;
                cx.notify();
            });
        })
        .footer(
            Button::primary("drw-demo-done", t, p.tr("Aplicar", "Apply")).on_click(
                move |_, _, cx| {
                    this_done.update(cx, |g, cx| {
                        g.state::<DrawerPageState>().open = false;
                        cx.notify();
                    });
                },
            ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .text_color(c.muted)
                .child(p.tr(
                    "En escritorio flota con 8 px de margen y radio 24 px; en ventanas menores de 680 px se pega al borde sin margen.",
                    "On desktop it floats with an 8 px inset and 24 px radius; below 680 px it snaps flush to the edge.",
                ))
                .child(p.tr(
                    "En Bottom las esquinas inferiores quedan rectas y el ancho se centra hasta 480 / 640 / 800 px según el tamaño (Sm / Md / Lg).",
                    "Bottom drawers square their bottom corners and center up to 480 / 640 / 800 px wide by size (Sm / Md / Lg).",
                )),
        );

    let stage = div().child(controls).child(drawer);

    p.section_page(
        p.tr(
            "Panel acoplado a un borde (Left, Right o Bottom) con curva SHEET al abrir y cierre power3.in en laterales o SHEET en Bottom. Cierra con Esc o clic fuera y devuelve el foco.",
            "Edge-docked sheet panel (Left, Right, or Bottom) with SHEET open and power3.in side / SHEET bottom exit curves. Esc or backdrop click closes and restores focus.",
        ),
        vec![p.example(
            p.tr("Left, Right y Bottom", "Left, Right, and Bottom"),
            Some(p.tr(
                "Abre desde cualquier borde y cambia el tamaño.",
                "Open from any edge and switch the size preset.",
            )),
            stage,
            Some("drawer"),
        )],
    )
}

/// `--open`: opens the Right drawer.
pub fn open(g: &mut Gallery, _window: &mut Window, _cx: &mut Context<Gallery>) {
    let st = g.state::<DrawerPageState>();
    st.side = DrawerSide::Right;
    st.open = true;
}
