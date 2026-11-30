//! Indicador y origen físico: `SlideIndicator` (`SWATCH` and `DOCK_PILL`) and `Morph`.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, Bounds, ElementId, FontWeight, Pixels, SharedString, Window, canvas, div, point,
    prelude::*, px, size,
};
use mk_theme::Radius;
use mk_ui::motion::{IndicatorMotion, Morph, SlideIndicator, lerp};
use mk_ui::{Button, Icon};

use super::{State, controls, on_click, well};
use crate::app::Gallery;
use crate::pages::P;

const TABS: [&str; 4] = ["Terminal", "Archivos", "Git", "Agentes"];
const THEMES: [&str; 3] = ["Sistema", "Oscuro", "Claro"];

pub struct Demo {
    swatch: SlideIndicator,
    swatch_sel: usize,
    dock: SlideIndicator,
    dock_sel: usize,
    morph: Morph,
    /// Window bounds of the popover's trigger and of its stage (written in prepaint).
    trigger: Rc<Cell<Option<Bounds<Pixels>>>>,
    stage: Rc<Cell<Option<Bounds<Pixels>>>>,
}

impl Default for Demo {
    fn default() -> Self {
        Self {
            swatch: SlideIndicator::new(),
            swatch_sel: 1,
            dock: SlideIndicator::with_motion(IndicatorMotion::DOCK_PILL),
            dock_sel: 0,
            morph: Morph::new(),
            trigger: Rc::new(Cell::new(None)),
            stage: Rc::new(Cell::new(None)),
        }
    }
}

/// A SegmentedControl-like row: the pill (`pill.layer`) slides between the options.
fn segmented(
    p: &P,
    id: &'static str,
    pill: &SlideIndicator,
    selected: usize,
    labels: &[&'static str],
    set: fn(&mut State, usize),
) -> AnyElement {
    let t = p.t;
    let c = t.colors;
    pill.select(Some(selected));
    let items = labels.iter().enumerate().map(|(i, label)| {
        let this = p.this.clone();
        div()
            .id(ElementId::NamedInteger(SharedString::from(id), i as u64))
            .relative()
            .h(px(28.0))
            .px(px(14.0))
            .rounded(px(9.0))
            .flex()
            .items_center()
            .justify_center()
            .whitespace_nowrap()
            .text_color(if i == selected { c.text } else { c.muted })
            .font_weight(if i == selected {
                FontWeight::MEDIUM
            } else {
                FontWeight::NORMAL
            })
            .cursor_pointer()
            .hover(move |s| s.text_color(c.text))
            // The measured box of this option (in prepaint).
            .child(pill.item(i))
            .child(*label)
            .on_click(move |_, _, cx| {
                this.update(cx, |g, cx| {
                    let s = g.state::<State>();
                    s.play();
                    set(s, i);
                    cx.notify();
                });
            })
    });
    div()
        .relative()
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(2.0))
        .p(px(3.0))
        .rounded(px(Radius::SM))
        .bg(c.surface_2)
        .font_family(t.typography.ui_family)
        .text_size(px(t.typography.ui_size_md))
        // First child: painted behind the options.
        .child(pill.layer(t.selected_fill(), px(9.0)))
        .children(items)
        .into_any_element()
}

fn slide_block(g: &mut Gallery, p: &P) -> AnyElement {
    let (swatch, swatch_sel, dock, dock_sel) = {
        let d = &g.state::<State>().indicator;
        (d.swatch.clone(), d.swatch_sel, d.dock.clone(), d.dock_sel)
    };
    let c = p.t.colors;
    let label = |text: &'static str| {
        div()
            .w(px(150.0))
            .flex_none()
            .whitespace_nowrap()
            .font_family(p.t.typography.mono_family)
            .text_size(px(12.0))
            .text_color(c.muted)
            .child(text)
    };
    let stage = well(p)
        .child(
            controls(16.0).child(label("SWATCH · 450 ms")).child(segmented(
                p,
                "indicator-swatch",
                &swatch,
                swatch_sel,
                &TABS,
                |s, i| s.indicator.swatch_sel = i,
            )),
        )
        .child(
            controls(16.0).child(label("DOCK_PILL · spring")).child(segmented(
                p,
                "indicator-dock",
                &dock,
                dock_sel,
                &THEMES,
                |s, i| s.indicator.dock_sel = i,
            )),
        )
        .child(p.caption(p.tr(
            "El segundo selector es un resorte: pasa de largo y vuelve. Cambia de opción antes de que llegue y el indicador sigue desde donde está pintado. Al redimensionar la ventana se recoloca al instante.",
            "The second one is a spring: it overshoots and comes back. Change option before it lands and the indicator carries on from where it is painted. Resizing the window re-places it at once.",
        )));
    p.example(
        "SlideIndicator",
        Some(p.tr(
            "La cápsula que se desliza tras las opciones (segmentados, pestañas). Cada opción se mide en prepaint y la cápsula interpola entre cajas medidas: nada en reposo.",
            "The pill that slides behind the options (segmented controls, tabs). Each option measures itself in prepaint and the pill interpolates between measured boxes: nothing at rest.",
        )),
        stage,
        Some("motion-slide-indicator"),
    )
}

/// A zero-size child that records the window bounds of its parent in prepaint.
fn measure(cell: &Rc<Cell<Option<Bounds<Pixels>>>>) -> impl IntoElement + use<> {
    let cell = cell.clone();
    canvas(move |bounds, _, _| cell.set(Some(bounds)), |_, (), _, _| {})
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .size_full()
}

fn morph_block(g: &mut Gallery, p: &P, window: &Window) -> AnyElement {
    let t = p.t;
    let c = t.colors;
    const W: f32 = 300.0;
    const H: f32 = 148.0;
    let (open, frame, trigger_cell, stage_cell) = {
        let d = &g.state::<State>().indicator;
        // The trigger's rect relative to the stage; `None` until both have been measured.
        let origin = d
            .trigger
            .get()
            .zip(d.stage.get())
            .map(|(tr, st)| Bounds::new(tr.origin - st.origin, tr.size));
        let top_left = origin.map_or(point(px(0.0), px(48.0)), |o| {
            point(o.origin.x, o.origin.y + o.size.height + px(8.0))
        });
        let final_bounds = Bounds::new(top_left, size(px(W), px(H)));
        (
            d.morph.is_open(),
            d.morph.tick(window, origin, final_bounds),
            d.trigger.clone(),
            d.stage.clone(),
        )
    };
    let toggle = |s: &mut State| {
        s.play();
        if s.indicator.morph.is_open() {
            s.indicator.morph.close();
        } else {
            s.indicator.morph.open();
        }
    };
    let trigger = div()
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .flex_none()
        .child(
            Button::tonal(
                "morph-trigger",
                &t,
                if open {
                    p.tr("Cerrar", "Close")
                } else {
                    p.tr("Abrir popover", "Open popover")
                },
            )
            .icon(Icon::Settings)
            .on_click(on_click(&p.this, toggle)),
        )
        .child(measure(&trigger_cell));
    let surface = frame.map(|f| {
        div()
            .absolute()
            .left(f.rect.origin.x)
            .top(f.rect.origin.y)
            .w(f.rect.size.width)
            .h(f.rect.size.height)
            .overflow_hidden()
            .rounded(px(lerp(10.0, 16.0, f.progress)))
            .bg(c.surface_3)
            .border_1()
            .border_color(c.outline_soft)
            .shadow(mk_ui::elevation::shadow(&t))
            .child(
                // The content keeps its final size and fades in while the shape travels.
                div()
                    .w(px(W))
                    .h(px(H))
                    .p(px(16.0))
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .opacity(f.content_opacity)
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(p.tr("Apariencia", "Appearance")),
                    )
                    .child(
                        div()
                            .text_size(px(13.0))
                            .line_height(px(20.0))
                            .text_color(c.muted)
                            .child(p.tr(
                                "Crece desde el botón que lo abrió y se pliega de vuelta en él.",
                                "It grows out of the button that opened it and folds back into it.",
                            )),
                    )
                    .child(div().flex().child(
                        Button::ghost("morph-close", &t, p.tr("Hecho", "Done")).on_click(on_click(
                            &p.this,
                            |s| {
                                s.play();
                                s.indicator.morph.close();
                            },
                        )),
                    )),
            )
    });
    let stage = well(p)
        .child(
            div()
                .relative()
                .w_full()
                .h(px(48.0 + 8.0 + H + 8.0))
                .child(trigger)
                .child(measure(&stage_cell))
                .children(surface),
        )
        .child(p.caption(p.tr(
            "Ábrelo y ciérralo varias veces seguidas, también a medias: invierte desde la caja pintada, sin saltos. Con movimiento reducido aparece y desaparece al instante.",
            "Open and close it several times in a row, even half-way: it reverses from the painted box, with no jump. Under reduced motion it appears and disappears at once.",
        )));
    p.example(
        "Morph · morph_rect",
        Some(p.tr(
            "Un popover que nace del rectángulo de su disparador (FLIP): la forma viaja de la caja del botón a la suya y el contenido se funde. Cerrar es el mismo camino de vuelta con CLOSE.",
            "A popover that is born from its trigger's rectangle (FLIP): the shape travels from the button's box to its own and the content fades in. Closing is the same path back with CLOSE.",
        )),
        stage,
        Some("motion-morph"),
    )
}

pub fn blocks(g: &mut Gallery, p: &P, window: &mut Window) -> Vec<AnyElement> {
    vec![slide_block(g, p), morph_block(g, p, window)]
}
