//! text_field page.

use gpui::{AnyElement, Context, Entity, Window, div, prelude::*, px};

use crate::app::Gallery;
use crate::pages::P;

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let d = &g.demo;
    let w = 320.0_f32.min(p.width - 48.0);
    let field = |label: &'static str, f: &Entity<mk_ui::TextField>| {
        div()
            .w(px(w))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(f.clone())
            .child(p.caption(label))
    };
    let basics = p
        .row(24.0)
        .child(field(p.tr("Con valor", "With a value"), &d.tf_name))
        .child(field(
            p.tr(
                "Placeholder · bórralo todo: error en vivo",
                "Placeholder · clear it: live error",
            ),
            &d.tf_empty,
        ))
        .child(field(
            p.tr("set_error(Some(..))", "set_error(Some(..))"),
            &d.tf_error,
        ))
        .child(field(
            p.tr(
                "set_invalid(true) · solo borde",
                "set_invalid(true) · border only",
            ),
            &d.tf_invalid,
        ));
    let variants = p
        .row(24.0)
        .child(field(
            p.tr("monospace(true) · elipsis", "monospace(true) · ellipsis"),
            &d.tf_mono,
        ))
        .child(field("password(true)", &d.tf_secret))
        .child(field("read_only(true)", &d.tf_frozen))
        .child(field("TextArea::area · lines(2, 5)", &d.ta_notes));
    p.section_page(
        p.tr(
            "El único campo de texto del kit: IME, portapapeles, selección, deshacer y elipsis al perder el foco. TextArea es el mismo tipo en multilínea. Emite TextFieldEvent (Changed, Submit, Cancel, Blur).",
            "The kit's only text input: IME, clipboard, selection, undo and an ellipsis when it loses focus. TextArea is the same type, multi-line. It emits TextFieldEvent (Changed, Submit, Cancel, Blur).",
        ),
        vec![
            p.example(p.tr("Estados", "States"), None, basics, Some("text-field")),
            p.example(p.tr("Variantes", "Variants"), None, variants, Some("text-field-variants")),
        ],
    )
}

/// `--open`: focuses the first field.
pub fn open(g: &mut Gallery, window: &mut Window, cx: &mut Context<Gallery>) {
    g.demo.tf_name.read(cx).focus(window);
}
