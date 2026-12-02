//! Snippets of the `code_block` page (compile-checked; see `snippets/mod.rs`).

use gpui::prelude::*;
use mk_theme::Theme;
use mk_ui::code_block::CodeBlock;

fn code_block(theme: &Theme) -> impl IntoElement {
    // [code-block]
    CodeBlock::new("snippet", theme, "fn main() {\n    println!(\"hola\");\n}")
        .title("main.rs")
        .lang("Rust")
        .highlight_lines([2])
        .copyable(true)
    // [/]
}
