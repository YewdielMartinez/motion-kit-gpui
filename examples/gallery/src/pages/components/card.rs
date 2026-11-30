//! card page.

use gpui::{AnyElement, Context, FontWeight, Window, div, prelude::*, px};
use mk_ui::{Card, CardTone, SectionLabel};

use crate::app::Gallery;
use crate::pages::P;

pub fn render(
    _g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let c = t.colors;
    let tones = p.row(12.0).p(px(12.0)).rounded(px(14.0)).bg(c.bg).children(
        [
            ("Base · surface_0", CardTone::Base),
            ("Raised · surface_1", CardTone::Raised),
            ("High · surface_2", CardTone::High),
        ]
        .into_iter()
        .map(|(label, tone)| {
            Card::new(t)
                .tone(tone, t)
                .w(px(180.0))
                .h(px(84.0))
                .p(px(14.0))
                .flex()
                .flex_col()
                .justify_end()
                .text_size(px(12.0))
                .text_color(c.muted)
                .child(label)
        }),
    );
    let nested = Card::new(t)
        .tone(CardTone::Base, t)
        .p(px(16.0))
        .max_w(px(520.0))
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(SectionLabel::new(t, p.tr("Apariencia", "Appearance")))
        .child(
            Card::new(t)
                .tone(CardTone::High, t)
                .p(px(14.0))
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .child(p.tr("Tarjeta dentro de tarjeta", "Card inside a card")),
                )
                .child(p.caption(p.tr(
                    "Cada nivel sube un tono. Sin bordes ni líneas.",
                    "Each level goes up one tone. No borders, no lines.",
                ))),
        )
        .child(
            SectionLabel::new(t, p.tr("Sección en mayúsculas", "Uppercase section"))
                .uppercase(true),
        );
    p.section_page(
        p.tr(
            "Todo lo que contiene contenido es una tarjeta redondeada que flota sobre un tono más bajo. SectionLabel titula grupos dentro de ella.",
            "Everything that holds content is a rounded card floating on a lower tone. SectionLabel titles the groups inside it.",
        ),
        vec![
            p.example(p.tr("Tonos", "Tones"), Some(p.tr("Sobre bg, como en una app real.", "On bg, as in a real app.")), div().flex().child(tones), None),
            p.example(p.tr("Anidada · SectionLabel", "Nested · SectionLabel"), None, nested, Some("card")),
        ],
    )
}
