//! focus_card page.

use gpui::{AnyElement, Context, FontWeight, Window, div, prelude::*, px};
use mk_ui::{CardTone, FocusCard, Icon};

use super::{click, noop};
use crate::app::Gallery;
use crate::pages::P;

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let items = [
        (
            Icon::Terminal,
            p.tr("Terminal", "Terminal"),
            p.tr("Una sola pestaña", "A single tab"),
        ),
        (
            Icon::Layout,
            p.tr("Dividido", "Split"),
            p.tr("Dos paneles", "Two panes"),
        ),
        (
            Icon::Agents,
            p.tr("Agentes", "Agents"),
            p.tr("Chat y procesos", "Chat and processes"),
        ),
    ];
    let w = ((p.width - 48.0 - 24.0) / 3.0).clamp(150.0, 220.0);
    let cards =
        p.row(12.0)
            .children(items.into_iter().enumerate().map(|(ix, (ic, title, sub))| {
                FocusCard::new(format!("fc-{ix}"), t)
                    .tone(CardTone::High)
                    .active(g.demo.focus_card == ix)
                    .on_click(click(&p.this, move |d| d.focus_card = ix))
                    .w(px(w))
                    .p(px(16.0))
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(mk_ui::icon(ic, 16.0, t.colors.text))
                    .child(div().font_weight(FontWeight::MEDIUM).child(title))
                    .child(p.caption(sub))
            }));
    let states = p
        .row(12.0)
        .child(
            p.cell(
                p.tr("Reposo", "Rest"),
                FocusCard::new("fc-rest", t)
                    .tone(CardTone::High)
                    .on_click(noop)
                    .p(px(14.0))
                    .child("tone(High)"),
            ),
        )
        .child(
            p.cell(
                p.tr("Activa", "Active"),
                FocusCard::new("fc-active", t)
                    .tone(CardTone::High)
                    .active(true)
                    .on_click(noop)
                    .p(px(14.0))
                    .child("active(true)"),
            ),
        )
        .child(
            p.cell(
                p.tr("Foco de teclado", "Keyboard focus"),
                FocusCard::new("fc-focus", t)
                    .tone(CardTone::High)
                    .on_click(noop)
                    .p(px(14.0))
                    .child("Tab"),
            ),
        );
    p.section_page(
        p.tr(
            "Una tarjeta entera que se enfoca y se pulsa: Tab la alcanza, Enter o Espacio la activan. Para presets, plantillas y elecciones grandes.",
            "A whole card that takes focus and clicks: Tab reaches it, Enter or Space activate it. For presets, templates and large choices.",
        ),
        vec![
            p.example(p.tr("Elección", "Choice"), None, cards, Some("focus-card")),
            p.example(p.tr("Estados", "States"), None, states, None),
        ],
    )
}
