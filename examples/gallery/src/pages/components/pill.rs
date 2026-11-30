//! pill page.

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::{DitherMeter, Icon, IconButton, Pill};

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
    let d = &g.demo;
    let tab_items = [
        (Icon::Terminal, "crates"),
        (Icon::Agents, "agent"),
        (Icon::Files, "docs"),
    ];
    let tabs = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(4.0))
        .children(tab_items.into_iter().enumerate().map(|(ix, (ic, label))| {
            Pill::new(format!("pill-tab-{ix}"), t)
                .icon(ic)
                .label(label)
                .active(d.tab == ix)
                .on_click(click(&p.this, move |d| d.tab = ix))
        }))
        .child(
            IconButton::new("pill-add", t, Icon::Plus)
                .size(28.0)
                .emphasize_on_hover(true),
        );
    // Compact pills live on a status bar (bg): paint one so their surface_1 reads.
    let chips = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(8.0))
        .px(px(8.0))
        .py(px(6.0))
        .rounded(px(10.0))
        .bg(t.colors.bg)
        .child(
            Pill::compact("pill-branch", t)
                .icon(Icon::GitBranch)
                .label("main")
                .tooltip(p.tr("Rama main · limpia", "Branch main · clean")),
        )
        .child(
            Pill::compact("pill-tokens", t)
                .label("Tokens 12.4M")
                .child(DitherMeter::new(t).value(Some(0.42)))
                .tooltip(p.tr("Facturable: 12.4M\nestimado", "Billable: 12.4M\nestimated")),
        )
        .child(Pill::compact("pill-ram", t).label("RAM 76 MB"));
    let states = p
        .row(24.0)
        .child(
            p.cell(
                p.tr("Reposo", "Rest"),
                Pill::new("pill-rest", t)
                    .icon(Icon::Files)
                    .label("docs")
                    .on_click(noop),
            ),
        )
        .child(
            p.cell(
                p.tr("Activa", "Active"),
                Pill::new("pill-on", t)
                    .icon(Icon::Files)
                    .label("docs")
                    .active(true)
                    .on_click(noop),
            ),
        )
        .child(
            p.cell(
                p.tr("Foco de teclado", "Keyboard focus"),
                Pill::new("pill-focus", t)
                    .icon(Icon::Files)
                    .label("docs")
                    .on_click(noop),
            ),
        )
        .child(
            p.cell(
                p.tr("Deshabilitada", "Disabled"),
                Pill::new("pill-disabled", t)
                    .icon(Icon::Files)
                    .label("docs")
                    .disabled(true)
                    .on_click(noop),
            ),
        )
        .child(p.cell(
            p.tr("Sin clic (etiqueta)", "No click (label)"),
            Pill::new("pill-static", t).label("v0.1.0"),
        ));
    let nav_items = [
        (Icon::Terminal, p.tr("Terminal", "Terminal")),
        (Icon::GitBranch, "Git"),
        (
            Icon::Files,
            p.tr(
                "Archivos con un nombre muy, muy largo que se corta",
                "Files with a very, very long name that gets cut",
            ),
        ),
    ];
    let nav = div()
        .w(px(260.0))
        .p(px(6.0))
        .rounded(px(14.0))
        .bg(t.colors.bg)
        .flex()
        .flex_col()
        .gap(px(2.0))
        .children(nav_items.into_iter().enumerate().map(|(ix, (ic, label))| {
            Pill::new(format!("pill-nav-{ix}"), t)
                .full_width(true)
                .icon(ic)
                .label(label)
                .active(d.nav == ix)
                .on_click(click(&p.this, move |d| d.nav = ix))
        }));
    p.section_page(
        p.tr(
            "La píldora es pestaña, chip de barra de estado y fila de navegación, en cápsula (rounded_full). El estado activo usa selected_fill / on_selected y el hover/press usa state_layer.",
            "The pill is a tab, a status-bar chip and a navigation row, shaped as a capsule (rounded_full). Active state uses selected_fill / on_selected and hover/press uses state_layer.",
        ),
        vec![
            p.example(
                p.tr("Pestañas y chips", "Tabs and chips"),
                Some(p.tr("Pill::new es de 28 px; Pill::compact de 20 px, con fondo surface_1 y cualquier hijo (aquí un DitherMeter).", "Pill::new is 28 px; Pill::compact is 20 px, on surface_1 and with any child (a DitherMeter here).")),
                div().flex().flex_col().items_start().gap(px(16.0)).child(tabs).child(chips),
                Some("pill-tabs"),
            ),
            p.example(p.tr("Estados", "States"), None, states, None),
            p.example(
                p.tr("Lista de navegación", "Navigation list"),
                Some(p.tr("full_width(true) ocupa la fila y corta la etiqueta con elipsis.", "full_width(true) fills the row and ellipsizes the label.")),
                nav,
                Some("pill-nav"),
            ),
        ],
    )
}
