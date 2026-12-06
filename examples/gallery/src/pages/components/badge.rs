//! badge page: `Badge` (static label) and `SectionHeader` (compact collapsible header).

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::{Badge, BadgeSize, BadgeTone, Icon, IconButton, ListRow, SectionHeader};

use crate::app::Gallery;
use crate::pages::P;

struct SectionsState {
    open: [bool; 2],
}

impl Default for SectionsState {
    fn default() -> Self {
        Self {
            open: [true, false],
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
    let open = g.state::<SectionsState>().open;

    let tones = p
        .row(10.0)
        .items_center()
        .child(Badge::new(t, p.tr("Neutro", "Neutral")))
        .child(Badge::new(t, p.tr("Acento", "Accent")).tone(BadgeTone::Accent))
        .child(Badge::new(t, p.tr("Resuelta", "Resolved")).tone(BadgeTone::Success))
        .child(
            Badge::new(t, p.tr("Borrador", "Draft"))
                .tone(BadgeTone::Warning)
                .dot(true),
        )
        .child(
            Badge::new(t, p.tr("Error", "Error"))
                .tone(BadgeTone::Error)
                .icon(Icon::Close),
        );
    let sizes = p
        .row(10.0)
        .items_center()
        .child(Badge::new(t, "47 archivos"))
        .child(Badge::new(t, "47").size(BadgeSize::Sm).mono(true))
        .child(Badge::new(t, "6 notas").size(BadgeSize::Sm));

    let section = |ix: usize, title: &'static str, rows: usize| {
        let this = p.this.clone();
        let header = SectionHeader::new(
            gpui::SharedString::from(format!("badge-sec-{ix}")),
            t,
            title,
        )
        .open(open[ix])
        .count(rows)
        .action(
            IconButton::new(format!("badge-sec-add-{ix}"), t, Icon::Plus)
                .size(22.0)
                .passthrough(true)
                .on_click(|_, _, _| {}),
        )
        .on_toggle(move |next, _, cx| {
            this.update(cx, |g, cx| {
                g.state::<SectionsState>().open[ix] = next;
                cx.notify();
            });
        });
        div()
            .w_full()
            .flex()
            .flex_col()
            .child(header)
            .children(open[ix].then(|| {
                div().flex().flex_col().children((0..rows.min(3)).map(|r| {
                    ListRow::new(("badge-sec-row", ix * 10 + r), t)
                        .title(format!("{title} {r}"))
                        .on_click(|_, _, _| {})
                }))
            }))
    };
    let sidebar = div()
        .w(px(300.0))
        .p(px(8.0))
        .rounded(px(14.0))
        .bg(c.surface_1)
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(section(0, p.tr("Proyectos", "Projects"), 12))
        .child(section(1, p.tr("Hilos recientes", "Recent threads"), 4));

    p.section_page(
        p.tr(
            "Badge: etiqueta estática (contadores, estados) que no recibe foco ni ratón. SectionHeader: cabecera compacta y plegable para secciones de una barra lateral.",
            "Badge: a static label (counters, states) that takes neither focus nor pointer. SectionHeader: a compact collapsible header for sidebar sections.",
        ),
        vec![
            p.example(
                p.tr("Tonos", "Tones"),
                Some(p.tr(
                    "BadgeTone::{Neutral, Accent, Success, Warning, Error}; con icono o punto de estado.",
                    "BadgeTone::{Neutral, Accent, Success, Warning, Error}; with an icon or a state dot.",
                )),
                tones,
                None,
            ),
            p.example(
                p.tr("Tamaños y cifras", "Sizes and figures"),
                Some(p.tr(
                    "Md 22 px y Sm 18 px; .mono(true) para contadores que no cambian de ancho.",
                    "Md 22 px and Sm 18 px; .mono(true) for counters that keep their width.",
                )),
                sizes,
                None,
            ),
            p.example(
                p.tr("SectionHeader en una barra lateral", "SectionHeader in a sidebar"),
                Some(p.tr(
                    "El chevron gira 200 ms; la acción «+» aparece al pasar el ratón y no se traga la rueda. El cuerpo lo pinta quien llama cuando open es true.",
                    "The chevron turns in 200 ms; the \"+\" action appears on hover and does not swallow the wheel. The caller renders the body while open is true.",
                )),
                sidebar,
                None,
            ),
        ],
    )
}
