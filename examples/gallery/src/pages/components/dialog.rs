//! dialog page.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{AnyElement, Bounds, Context, Pixels, Rgba, Window, canvas, div, prelude::*, px, rgb};
use mk_ui::{Button, Dialog, DialogSize, DialogVariant, SegmentedControl, Toggle};

use crate::app::Gallery;
use crate::pages::P;

pub struct DialogPageState {
    open: bool,
    variant: DialogVariant,
    size_ix: usize,
    dividers: bool,
    origin: Option<Bounds<Pixels>>,
    origin_color: Option<Rgba>,
    origin_radius: Option<f32>,
    morph_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    sheet_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
}

impl Default for DialogPageState {
    fn default() -> Self {
        Self {
            open: false,
            variant: DialogVariant::Morph,
            size_ix: 1,
            dividers: false,
            origin: None,
            origin_color: None,
            origin_radius: None,
            morph_bounds: Rc::new(Cell::new(None)),
            sheet_bounds: Rc::new(Cell::new(None)),
        }
    }
}

const SIZES: [DialogSize; 4] = [
    DialogSize::Sm,
    DialogSize::Md,
    DialogSize::Lg,
    DialogSize::Xl,
];

fn tracked(slot: Rc<Cell<Option<Bounds<Pixels>>>>, el: impl IntoElement) -> AnyElement {
    div()
        .relative()
        .flex_none()
        .child(el)
        .child(
            canvas(move |b, _, _| slot.set(Some(b)), |_, (), _, _| {})
                .absolute()
                .inset_0(),
        )
        .into_any_element()
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let c = t.colors;
    let tonal_bg = rgb(t.mk_roles().secondary_soft);
    let (
        open,
        variant,
        size_ix,
        dividers,
        origin,
        origin_color,
        origin_radius,
        morph_bounds,
        sheet_bounds,
    ) = {
        let st = g.state::<DialogPageState>();
        (
            st.open,
            st.variant,
            st.size_ix,
            st.dividers,
            st.origin,
            st.origin_color,
            st.origin_radius,
            st.morph_bounds.clone(),
            st.sheet_bounds.clone(),
        )
    };
    let size = SIZES[size_ix.min(SIZES.len() - 1)];

    let this_morph = p.this.clone();
    let mb = morph_bounds.clone();
    let open_morph = tracked(
        morph_bounds,
        Button::primary("dlg-open-morph", t, p.tr("Abrir morph", "Open morph")).on_click(
            move |_, _, cx| {
                this_morph.update(cx, |g, cx| {
                    let st = g.state::<DialogPageState>();
                    st.variant = DialogVariant::Morph;
                    st.origin = mb.get();
                    st.origin_color = Some(c.accent);
                    st.origin_radius = Some(18.0);
                    st.open = true;
                    cx.notify();
                });
            },
        ),
    );

    let this_sheet = p.this.clone();
    let sb = sheet_bounds.clone();
    let open_sheet = tracked(
        sheet_bounds,
        Button::tonal("dlg-open-sheet", t, p.tr("Abrir hoja", "Open sheet")).on_click(
            move |_, _, cx| {
                this_sheet.update(cx, |g, cx| {
                    let st = g.state::<DialogPageState>();
                    st.variant = DialogVariant::Sheet;
                    st.origin = sb.get();
                    st.origin_color = Some(tonal_bg);
                    st.origin_radius = Some(18.0);
                    st.open = true;
                    cx.notify();
                });
            },
        ),
    );

    let this_size = p.this.clone();
    let size_picker = SegmentedControl::new("dlg-size-seg", t, ["Sm", "Md", "Lg", "Xl"])
        .compact(true)
        .selected(size_ix)
        .on_change(move |ix, _, cx| {
            this_size.update(cx, |g, cx| {
                g.state::<DialogPageState>().size_ix = ix;
                cx.notify();
            });
        });

    let this_div = p.this.clone();
    let div_toggle = Toggle::new("dlg-div-tg", t)
        .on(dividers)
        .on_change(move |on, _, cx| {
            this_div.update(cx, |g, cx| {
                g.state::<DialogPageState>().dividers = on;
                cx.notify();
            });
        });

    let controls = div()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(p.row(12.0).child(open_morph).child(open_sheet))
        .child(
            p.row(20.0)
                .items_center()
                .child(p.cell(p.tr("Tamaño", "Size"), size_picker))
                .child(p.cell(p.tr("Divisores", "Dividers"), div_toggle)),
        );

    let this_close = p.this.clone();
    let this_cancel = p.this.clone();
    let this_ok = p.this.clone();
    let modal = Dialog::new("gallery-dialog", t)
        .open(open)
        .origin(origin)
        .origin_color(origin_color)
        .origin_radius(origin_radius)
        .variant(variant)
        .size(size)
        .dividers(dividers)
        .title(p.tr("Crear espacio de trabajo", "Create workspace"))
        .description(p.tr(
            "Crece desde el botón con Morph o sube desde abajo como hoja.",
            "Morphs out of its trigger button or rises from the bottom as a sheet.",
        ))
        .on_close(move |_, cx| {
            this_close.update(cx, |g, cx| {
                g.state::<DialogPageState>().open = false;
                cx.notify();
            });
        })
        .footer(
            div()
                .flex()
                .flex_row()
                .gap(px(8.0))
                .child(
                    Button::ghost("dlg-demo-cancel", t, p.tr("Cancelar", "Cancel")).on_click(
                        move |_, _, cx| {
                            this_cancel.update(cx, |g, cx| {
                                g.state::<DialogPageState>().open = false;
                                cx.notify();
                            });
                        },
                    ),
                )
                .child(
                    Button::primary("dlg-demo-ok", t, p.tr("Confirmar", "Confirm")).on_click(
                        move |_, _, cx| {
                            this_ok.update(cx, |g, cx| {
                                g.state::<DialogPageState>().open = false;
                                cx.notify();
                            });
                        },
                    ),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .text_color(c.muted)
                .child(p.tr(
                    "El foco queda atrapado dentro del diálogo (Tab y Shift+Tab dan la vuelta). Esc o clic en el velo cierran y devuelven el foco al disparador.",
                    "Focus is trapped inside the dialog (Tab and Shift+Tab wrap). Esc or backdrop click close and restore focus to the trigger.",
                ))
                .child(p.tr(
                    "Tamaños disponibles: Sm (360 px), Md (440 px), Lg (640 px) y Xl (900 px), limitados al ancho de la ventana.",
                    "Available sizes: Sm (360 px), Md (440 px), Lg (640 px), and Xl (900 px), clamped to viewport width.",
                )),
        );

    let stage = div().child(controls).child(modal);

    p.section_page(
        p.tr(
            "Superficie modal que crece desde el disparador (Morph) o sube desde el borde inferior (Sheet). Atrapa Tab/Shift+Tab, cierra con Esc o clic fuera y devuelve el foco.",
            "Modal surface that morphs from its trigger (Morph) or rises from the bottom edge (Sheet). Traps Tab/Shift+Tab, closes on Esc or backdrop click, and restores focus.",
        ),
        vec![p.example(
            p.tr("Morph, Sheet y tamaños", "Morph, Sheet, and sizes"),
            Some(p.tr(
                "Elige tamaño o divisores y abre con Morph o Sheet.",
                "Pick a size or dividers and open as Morph or Sheet.",
            )),
            stage,
            Some("dialog"),
        )],
    )
}

/// `--open`: opens the Morph dialog.
pub fn open(g: &mut Gallery, _window: &mut Window, _cx: &mut Context<Gallery>) {
    let st = g.state::<DialogPageState>();
    st.variant = DialogVariant::Morph;
    st.open = true;
}
