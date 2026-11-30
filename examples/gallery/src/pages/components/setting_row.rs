//! setting_row page.

use gpui::{AnyElement, Context, Window, prelude::*, px};
use mk_theme::rgb;
use mk_ui::{Button, Card, CardTone, SegmentedControl, SettingRow, Slider, SwatchRow, Toggle};

use super::{noop, upd};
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
    let narrow = p.width < 560.0;
    let card = Card::new(t)
        .tone(CardTone::High, t)
        .p(px(8.0))
        .max_w(px(640.0))
        .flex()
        .flex_col()
        .child(
            SettingRow::new(
                t,
                p.tr("Hook de estado", "Status hook"),
                Toggle::new("sr-hook", t)
                    .on(d.toggles[0])
                    .on_change(upd(&p.this, |d, on| d.toggles[0] = on)),
            )
            .description(p.tr(
                "Avisa al terminal cuando un agente termina.",
                "Tells the terminal when an agent finishes.",
            ))
            .padded(true)
            .stacked(narrow),
        )
        .child(
            SettingRow::new(
                t,
                p.tr("Densidad", "Density"),
                SegmentedControl::new(
                    "sr-density",
                    t,
                    [p.tr("Compacta", "Compact"), p.tr("Cómoda", "Comfortable")],
                )
                .compact(true)
                .selected(d.density.min(1))
                .on_change(upd(&p.this, |d, ix| d.density = ix)),
            )
            .padded(true)
            .stacked(narrow),
        )
        .child(
            SettingRow::new(
                t,
                p.tr("Translucidez de la barra lateral", "Sidebar translucency"),
                Slider::new("sr-alpha", t)
                    .range(0.0, 100.0)
                    .value(d.opacity)
                    .step(1.0)
                    .width(160.0)
                    .on_change(upd(&p.this, |d, v| d.opacity = v)),
            )
            .description(format!("{:.0} %", d.opacity))
            .padded(true)
            .stacked(narrow),
        )
        .child(
            SettingRow::new(
                t,
                p.tr("Ruta del shell", "Shell path"),
                Button::tonal("sr-browse", t, p.tr("Examinar", "Browse")).on_click(noop),
            )
            .description("C:\\Program Files\\PowerShell\\7\\pwsh.exe")
            .error(Some(
                p.tr("El archivo no existe.", "The file does not exist.")
                    .into(),
            ))
            .padded(true)
            .stacked(narrow),
        );
    let stacked = Card::new(t)
        .tone(CardTone::High, t)
        .p(px(8.0))
        .max_w(px(420.0))
        .child(
            SettingRow::new(
                t,
                p.tr("Acento", "Accent"),
                SwatchRow::new("sr-sw", t, crate::app::ACCENTS.map(rgb))
                    .selected(Some(d.swatch))
                    .on_select(upd(&p.this, |d, ix| d.swatch = ix)),
            )
            .description(p.tr(
                "stacked(true): el control va debajo.",
                "stacked(true): the control goes below.",
            ))
            .padded(true)
            .stacked(true),
        );
    p.section_page(
        p.tr(
            "La fila de ajustes: etiqueta, descripción y error a la izquierda; el control a la derecha, o debajo con stacked(true) cuando no cabe. El texto nunca baja de 120 px de ancho.",
            "The settings row: label, description and error on the left; the control on the right, or below with stacked(true) when it does not fit. The text never drops under 120 px.",
        ),
        vec![
            p.example(p.tr("Lado a lado", "Side by side"), None, card, Some("setting-row")),
            p.example(p.tr("Apilada", "Stacked"), None, stacked, None),
        ],
    )
}
