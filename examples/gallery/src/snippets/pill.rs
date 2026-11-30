//! Snippets of the `pill` page (compile-checked; see `snippets/mod.rs`).

use gpui::{Entity, div, prelude::*, px};
use mk_theme::Theme;
use mk_ui::{DitherMeter, Icon, Pill};

use super::Settings;

fn pill_tabs(theme: &Theme) -> impl IntoElement {
    // [pill-tabs]
    div()
        .flex()
        .gap(px(4.0))
        .child(
            Pill::new("t0", theme)
                .icon(Icon::Terminal)
                .label("crates")
                .active(true),
        )
        .child(
            Pill::new("t1", theme)
                .icon(Icon::Agents)
                .label("agent")
                .on_click(|_, _, _| {}),
        )
        .child(
            Pill::new("t2", theme)
                .icon(Icon::Files)
                .label("docs")
                .disabled(true),
        )
        .child(
            Pill::compact("branch", theme)
                .icon(Icon::GitBranch)
                .label("main")
                .tooltip("Rama main · limpia"),
        )
        .child(
            Pill::compact("tokens", theme)
                .label("Tokens 12.4M")
                .child(DitherMeter::new(theme).value(Some(0.42))),
        )
    // [/]
}

fn pill_nav(theme: &Theme, this: Entity<Settings>, selected: usize) -> impl IntoElement {
    // [pill-nav]
    div().flex().flex_col().gap(px(2.0)).children(
        ["Terminal", "Git", "Archivos"]
            .into_iter()
            .enumerate()
            .map(|(ix, label)| {
                let this = this.clone();
                Pill::new(format!("nav-{ix}"), theme)
                    .full_width(true)
                    .label(label)
                    .active(selected == ix)
                    .on_click(move |_, _, cx| {
                        this.update(cx, |s, cx| {
                            s.selected = ix;
                            cx.notify();
                        })
                    })
            }),
    )
    // [/]
}
