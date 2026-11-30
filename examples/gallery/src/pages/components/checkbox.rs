//! checkbox page.

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::{Checkbox, Icon, RadioCard, RadioCards, RadioGroup, RadioRow};

use super::upd;
use crate::app::Gallery;
use crate::pages::P;

struct CheckboxState {
    indeterminate: bool,
    indeterminate_checked: bool,
    radio_card: usize,
    radio_card_v: usize,
}

impl Default for CheckboxState {
    fn default() -> Self {
        Self {
            indeterminate: true,
            indeterminate_checked: false,
            radio_card: 1,
            radio_card_v: 0,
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
    let (indeterminate, indeterminate_checked, rc_h, rc_v) = {
        let st = g.state::<CheckboxState>();
        (
            st.indeterminate,
            st.indeterminate_checked,
            st.radio_card,
            st.radio_card_v,
        )
    };
    let d = &g.demo;
    let this_ind = p.this.clone();
    let this_rc_h = p.this.clone();
    let this_rc_v = p.this.clone();

    let checks = p
        .row(32.0)
        .child(
            p.cell(
                p.tr("Marcada", "Checked"),
                Checkbox::new("ck-a", t)
                    .label(p.tr("Enviar diagnósticos", "Send diagnostics"))
                    .checked(d.checks[0])
                    .on_change(upd(&p.this, |d, v| d.checks[0] = v)),
            ),
        )
        .child(
            p.cell(
                p.tr("Sin marcar", "Unchecked"),
                Checkbox::new("ck-b", t)
                    .label(p.tr("Recordar sesión", "Remember session"))
                    .checked(d.checks[1])
                    .on_change(upd(&p.this, |d, v| d.checks[1] = v)),
            ),
        )
        .child(
            p.cell(
                p.tr("Indeterminada", "Indeterminate"),
                Checkbox::new("ck-ind", t)
                    .label(p.tr("Seleccionar todo", "Select all"))
                    .checked(indeterminate_checked)
                    .indeterminate(indeterminate)
                    .on_change(move |v, _, cx| {
                        this_ind.update(cx, |g, cx| {
                            let st = g.state::<CheckboxState>();
                            st.indeterminate = false;
                            st.indeterminate_checked = v;
                            cx.notify();
                        });
                    }),
            ),
        )
        .child(
            p.cell(
                p.tr("Foco de teclado", "Keyboard focus"),
                Checkbox::new("ck-focus", t)
                    .label("Focus")
                    .checked(true)
                    .on_change(|_, _, _| {}),
            ),
        )
        .child(
            p.cell(
                p.tr("Deshabilitada", "Disabled"),
                Checkbox::new("ck-off", t)
                    .label(p.tr("Bloqueada", "Locked"))
                    .checked(true)
                    .disabled(true),
            ),
        );

    let opts = [
        p.tr("Compacta", "Compact"),
        p.tr("Cómoda", "Comfortable"),
        p.tr("Amplia", "Spacious"),
    ];
    let radios = p
        .row(40.0)
        .child(
            p.cell(
                "horizontal(true)",
                RadioGroup::new("rg-h", t, opts)
                    .selected(Some(d.density))
                    .horizontal(true)
                    .on_change(upd(&p.this, |d, ix| d.density = ix)),
            ),
        )
        .child(
            p.cell(
                p.tr("Vertical", "Vertical"),
                RadioGroup::new("rg-v", t, opts)
                    .selected(Some(d.density))
                    .on_change(upd(&p.this, |d, ix| d.density = ix)),
            ),
        )
        .child(
            p.cell(
                p.tr("Foco (2.ª opción)", "Focus (2nd option)"),
                RadioGroup::new("rg-focus", t, opts)
                    .selected(Some(0))
                    .on_change(|_, _, _| {}),
            ),
        )
        .child(
            p.cell(
                p.tr("Deshabilitado", "Disabled"),
                RadioGroup::new("rg-off", t, opts)
                    .selected(Some(2))
                    .disabled(true),
            ),
        );

    let cards = div()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(
            p.cell(
                "horizontal(true)",
                RadioCards::new(
                    "rc-h",
                    t,
                    [
                        RadioCard::new(p.tr("Rápido", "Fast"))
                            .description(p.tr("Respuestas cortas", "Short answers"))
                            .icon(Icon::Terminal),
                        RadioCard::new(p.tr("Equilibrado", "Balanced"))
                            .description(p.tr("Uso diario", "Daily driver"))
                            .icon(Icon::Agents),
                        RadioCard::new(p.tr("Profundo", "Deep"))
                            .description(p.tr("Más razonamiento", "More reasoning"))
                            .icon(Icon::Layout),
                    ],
                )
                .selected(Some(rc_h))
                .horizontal(true)
                .on_change(move |ix, _, cx| {
                    this_rc_h.update(cx, |g, cx| {
                        g.state::<CheckboxState>().radio_card = ix;
                        cx.notify();
                    });
                }),
            ),
        )
        .child(
            p.row(24.0)
                .child(
                    p.cell(
                        p.tr("Vertical (con deshabilitada)", "Vertical (with disabled)"),
                        div().w(px(280.0)).child(
                            RadioCards::new(
                                "rc-v",
                                t,
                                [
                                    RadioCard::new(p.tr("Estándar", "Standard")).description(p.tr(
                                        "Incluido en todos los planes",
                                        "Included in all plans",
                                    )),
                                    RadioCard::new(p.tr("Pro", "Pro"))
                                        .description(p.tr("Límites ampliados", "Higher limits")),
                                    RadioCard::new(p.tr("Empresa", "Enterprise"))
                                        .description(p.tr("No disponible aún", "Not available yet"))
                                        .disabled(true),
                                ],
                            )
                            .selected(Some(rc_v))
                            .on_change(move |ix, _, cx| {
                                this_rc_v.update(cx, |g, cx| {
                                    g.state::<CheckboxState>().radio_card_v = ix;
                                    cx.notify();
                                });
                            }),
                        ),
                    ),
                )
                .child(
                    p.cell(
                        p.tr("Foco (2.ª tarjeta)", "Focus (2nd card)"),
                        div().w(px(200.0)).child(
                            RadioCards::new("rc-focus", t, ["A", "B"])
                                .selected(Some(0))
                                .horizontal(true)
                                .on_change(|_, _, _| {}),
                        ),
                    ),
                )
                .child(
                    p.cell(
                        p.tr("Deshabilitado", "Disabled"),
                        div().w(px(200.0)).child(
                            RadioCards::new("rc-off", t, ["A", "B"])
                                .selected(Some(1))
                                .horizontal(true)
                                .disabled(true),
                        ),
                    ),
                ),
        );

    let models = [
        (
            p.tr("Rápido", "Fast"),
            p.tr(
                "Modelo pequeño, respuestas cortas",
                "Small model, short answers",
            ),
        ),
        (
            p.tr("Equilibrado", "Balanced"),
            p.tr("El de siempre", "The default"),
        ),
        (
            p.tr("Profundo", "Deep"),
            p.tr(
                "Más razonamiento, más tokens",
                "More reasoning, more tokens",
            ),
        ),
    ];
    let rows = div()
        .max_w(px(420.0))
        .flex()
        .flex_col()
        .gap(px(4.0))
        .children(models.into_iter().enumerate().map(|(ix, (title, sub))| {
            let sub_color = if d.radio_row == ix {
                t.on_selected()
            } else {
                c.muted
            };
            RadioRow::new("rr-model", ix, 3, t)
                .selected(Some(d.radio_row))
                .on_select(upd(&p.this, |d, i| d.radio_row = i))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(title)
                        .child(div().text_size(px(12.0)).text_color(sub_color).child(sub)),
                )
        }));

    p.section_page(
        p.tr(
            "Casilla (con estado indeterminado); RadioGroup, RadioCards con indicador deslizante y RadioRow para elección exclusiva.",
            "Checkbox (with indeterminate state); RadioGroup, RadioCards with sliding indicator and RadioRow for exclusive choice.",
        ),
        vec![
            p.example("Checkbox", None, checks, Some("checkbox")),
            p.example("RadioGroup", None, radios, Some("radio-group")),
            p.example(
                "RadioCards",
                Some(p.tr(
                    "Tarjetas con indicador deslizante (`SWATCH` 450 ms) e icono o descripción opcional.",
                    "Cards with a sliding indicator (`SWATCH` 450 ms) and optional icon or description.",
                )),
                cards,
                Some("radio-cards"),
            ),
            p.example(
                "RadioRow",
                Some(p.tr(
                    "Filas grandes con cualquier contenido.",
                    "Large rows with any content.",
                )),
                rows,
                Some("radio-row"),
            ),
        ],
    )
}
