//! code_block page.

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::code_block::CodeBlock;

use crate::app::Gallery;
use crate::pages::P;

const SAMPLE_RUST: &str = r#"use mk_ui::motion::{Tween, duration, ease};

pub fn animate_scale(tween: &mut Tween<f32>, target: f32) {
    tween.to(target, duration::BASE, ease::SIGNATURE);
}

#[cfg(test)]
mod tests {
    #[test]
    fn reaches_target() {
        assert_eq!(2 + 2, 4);
    }
}"#;

pub fn render(
    _g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let main_block = CodeBlock::new("cb-main", t, SAMPLE_RUST)
        .title("crates/mk_ui/src/motion/tween.rs")
        .lang("Rust")
        .highlight_lines([3, 4])
        .copy_id("cb-copy-focus")
        .max_height(px(220.0));

    let compact = CodeBlock::new(
        "cb-cli",
        t,
        "cargo fmt --all --check\ncargo clippy --workspace --all-targets -- -D warnings\ncargo test --workspace",
    )
    .title("Verificación")
    .lang("PowerShell")
    .line_numbers(false);

    p.section_page(
        p.tr(
            "Bloque de código en Geist Mono (reservada para código) con numeración opcional, líneas destacadas, desplazamiento sobre ScrollArea y botón de copiar con confirmación AnimatedCheck. Paridad: la aplicación aporta el resaltado sintáctico mediante HighlightStyle por rango.",
            "Code block in Geist Mono (reserved for code) with optional line numbers, highlighted lines, ScrollArea scrolling, and CopyButton feedback. Parity: applications supply syntax HighlightStyle ranges.",
        ),
        vec![
            p.example(
                p.tr("Con numeración y líneas destacadas", "With line numbers and highlighted lines"),
                None,
                div().w_full().child(main_block),
                Some("code-block"),
            ),
            p.example(
                p.tr("Sin numeración (comandos)", "Without line numbers (commands)"),
                None,
                div().w_full().child(compact),
                None,
            ),
        ],
    )
}
