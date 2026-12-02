//! disclosure page.

use std::time::Instant;

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::disclosure::{
    Accordion, AccordionItem, AccordionMode, Disclosure, toggle_multi, toggle_single,
};
use mk_ui::motion;

use crate::app::Gallery;
use crate::pages::P;

pub struct DisclosurePageState {
    single_open: bool,
    single_at: Option<Instant>,
    acc_single: Option<usize>,
    acc_single_at: Option<Instant>,
    acc_multi: [bool; 3],
    acc_multi_at: Option<Instant>,
}

impl Default for DisclosurePageState {
    fn default() -> Self {
        Self {
            single_open: true,
            single_at: None,
            acc_single: Some(0),
            acc_single_at: None,
            acc_multi: [true, false, true],
            acc_multi_at: None,
        }
    }
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let c = t.colors;
    let (single_open, single_at, acc_single, acc_single_at, acc_multi, acc_multi_at) = {
        let st = g.state::<DisclosurePageState>();
        (
            st.single_open,
            st.single_at,
            st.acc_single,
            st.acc_single_at,
            st.acc_multi,
            st.acc_multi_at,
        )
    };

    let this_single = p.this.clone();
    let individual = div()
        .w_full()
        .max_w(px(560.0))
        .p(px(14.0))
        .rounded(px(12.0))
        .bg(c.bg)
        .child(
            Disclosure::new(
                "disc-single",
                t,
                p.tr("Detalles de facturación", "Billing details"),
                single_open,
            )
            .description(p.tr(
                "Desglose mensual e impuestos por espacio de trabajo.",
                "Monthly breakdown and taxes per workspace.",
            ))
            .toggled_at(single_at)
            .on_toggle(move |next, _, cx| {
                this_single.update(cx, |g, cx| {
                    let st = g.state::<DisclosurePageState>();
                    st.single_open = next;
                    st.single_at = Some(motion::now());
                    cx.notify();
                });
            })
            .child(p.tr(
                "La factura se emite el primer día de cada ciclo. Los cambios de plan se prorratean automáticamente.",
                "Invoices are issued on the first day of each cycle. Plan changes are prorated automatically.",
            )),
        );

    let this_acc_s = p.this.clone();
    let accordion_single = div()
        .w_full()
        .max_w(px(560.0))
        .p(px(14.0))
        .rounded(px(12.0))
        .bg(c.bg)
        .child(
            Accordion::new("acc-single", t)
                .mode(AccordionMode::Single)
                .toggled_at(acc_single_at)
                .on_toggle(move |ix, _, _, cx| {
                    this_acc_s.update(cx, |g, cx| {
                        let st = g.state::<DisclosurePageState>();
                        st.acc_single = toggle_single(st.acc_single, ix);
                        st.acc_single_at = Some(motion::now());
                        cx.notify();
                    });
                })
                .item(
                    AccordionItem::new(
                        p.tr("Atajos de teclado", "Keyboard shortcuts"),
                        acc_single == Some(0),
                    )
                    .description(p.tr("Navegación y activación", "Navigation and activation"))
                    .child(p.tr(
                        "Tab recorre cada cabecera; Enter o Espacio abren y cierran la sección enfocada.",
                        "Tab moves across headers; Enter or Space expand and collapse the focused section.",
                    )),
                )
                .item(
                    AccordionItem::new(
                        p.tr("Medición automática", "Automatic height measurement"),
                        acc_single == Some(1),
                    )
                    .child(p.tr(
                        "El cuerpo se mide en prepaint sin fijar alturas manuales y vuelve a fluir en reposo abierto.",
                        "Body height is measured during prepaint without manual sizes and reflows freely once open.",
                    )),
                )
                .item(
                    AccordionItem::new(
                        p.tr("Cero frames en reposo", "Zero frames at rest"),
                        acc_single == Some(2),
                    )
                    .child(p.tr(
                        "Solo pide frames durante la transición de 320 ms (cuerpo) y 250 ms (chevron).",
                        "Requests frames only while the 320 ms body and 250 ms chevron transitions are active.",
                    )),
                ),
        );

    let this_acc_m = p.this.clone();
    let accordion_multi = div()
        .w_full()
        .max_w(px(560.0))
        .p(px(14.0))
        .rounded(px(12.0))
        .bg(c.bg)
        .child(
            Accordion::new("acc-multi", t)
                .mode(AccordionMode::Multiple)
                .bordered(true)
                .toggled_at(acc_multi_at)
                .on_toggle(move |ix, _, _, cx| {
                    this_acc_m.update(cx, |g, cx| {
                        let st = g.state::<DisclosurePageState>();
                        toggle_multi(&mut st.acc_multi, ix);
                        st.acc_multi_at = Some(motion::now());
                        cx.notify();
                    });
                })
                .item(
                    AccordionItem::new(
                        p.tr("Registros de compilación", "Build logs"),
                        acc_multi[0],
                    )
                    .child(p.tr(
                        "Cada sección mantiene su estado abierto o cerrado de forma independiente.",
                        "Each section keeps its open or closed state independently.",
                    )),
                )
                .item(
                    AccordionItem::new(
                        p.tr("Variables de entorno", "Environment variables"),
                        acc_multi[1],
                    )
                    .child(p.tr(
                        "Variante bordeada con outline_soft y separación tonal de 6 px.",
                        "Bordered variant using outline_soft and 6 px tonal spacing.",
                    )),
                )
                .item(
                    AccordionItem::new(
                        p.tr("Diagnóstico del sistema", "System diagnostics"),
                        acc_multi[2],
                    )
                    .child(p.tr(
                        "Bajo movimiento reducido aplica el estado final al instante sin frames extra.",
                        "Under reduced motion it snaps to the target state at once with no extra frames.",
                    )),
                ),
        );

    let states = p
        .row(16.0)
        .p(px(14.0))
        .rounded(px(12.0))
        .bg(c.bg)
        .child(
            p.cell(
                p.tr("Reposo", "Rest"),
                div().w(px(210.0)).child(
                    Disclosure::new("disc-rest", t, p.tr("Cerrado", "Closed"), false)
                        .on_toggle(|_, _, _| {})
                        .child(p.tr("Contenido oculto.", "Hidden content.")),
                ),
            ),
        )
        .child(
            p.cell(
                p.tr("Foco de teclado", "Keyboard focus"),
                div().w(px(210.0)).child(
                    Disclosure::new("disc-focus", t, p.tr("Enfocado", "Focused"), false)
                        .on_toggle(|_, _, _| {})
                        .child(p.tr("Contenido.", "Content.")),
                ),
            ),
        )
        .child(
            p.cell(
                p.tr("Deshabilitado", "Disabled"),
                div().w(px(210.0)).child(
                    Disclosure::new("disc-disabled", t, p.tr("Deshabilitado", "Disabled"), false)
                        .disabled(true)
                        .on_toggle(|_, _, _| {})
                        .child(p.tr("No accesible.", "Not reachable.")),
                ),
            ),
        );

    p.section_page(
        p.tr(
            "Secciones desplegables y acordeones con medición automática de altura. Paridad web (create-details.ts): cuerpo (altura y opacidad) en 320 ms y chevron en 250 ms con curva SIGNATURE (0° → 90° con Icon::ChevronRight estándar de escritorio). Cero frames en reposo.",
            "Expandable sections and accordions with automatic height measurement. Web parity (create-details.ts): body height and opacity in 320 ms and chevron in 250 ms on SIGNATURE (0° → 90° using desktop Icon::ChevronRight). Zero frames at rest.",
        ),
        vec![
            p.example(
                p.tr("Disclosure individual", "Single Disclosure"),
                Some(p.tr(
                    "Cabecera clicable con subtítulo opcional y cuerpo que fluye al terminar la transición de 320 ms.",
                    "Clickable header with optional description and body that reflows naturally after the 320 ms transition.",
                )),
                individual,
                Some("disclosure"),
            ),
            p.example(
                p.tr("Accordion · Single", "Accordion · Single"),
                Some(p.tr(
                    "Un único ítem abierto a la vez mediante toggle_single; el anterior se pliega mientras el nuevo se abre.",
                    "A single open item at a time via toggle_single; the previous item folds while the new one opens.",
                )),
                accordion_single,
                None,
            ),
            p.example(
                p.tr("Accordion · Multiple (bordeado)", "Accordion · Multiple (bordered)"),
                Some(p.tr(
                    "Varios ítems abiertos en paralelo con toggle_multi y borde outline_soft.",
                    "Multiple items open in parallel via toggle_multi with outline_soft border.",
                )),
                accordion_multi,
                None,
            ),
            p.example(
                p.tr("Estados", "States"),
                Some(p.tr(
                    "Reposo, foco de teclado (anillo de 2 px) y deshabilitado (opacidad 0.38).",
                    "Rest, keyboard focus (2 px ring), and disabled (0.38 opacity).",
                )),
                states,
                None,
            ),
        ],
    )
}
