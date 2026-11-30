//! text_field page.

use gpui::{AnyElement, Context, Entity, SharedString, Window, div, prelude::*, px};
use mk_theme::Theme;
use mk_ui::{Button, Field, FieldSize, TextField, TextFieldEvent};

use crate::app::Gallery;
use crate::pages::P;

#[derive(Default)]
struct State {
    lg: Option<Entity<TextField>>,
    disabled: Option<Entity<TextField>>,
    validated: Option<Entity<TextField>>,
    validated_error: Option<SharedString>,
    last_theme: Option<Theme>,
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    cx: &mut Context<Gallery>,
) -> AnyElement {
    let theme = p.t;
    let (lg_opt, disabled_opt, validated_opt, last_theme) = {
        let st = g.state::<State>();
        (
            st.lg.clone(),
            st.disabled.clone(),
            st.validated.clone(),
            st.last_theme,
        )
    };

    let lg = match lg_opt {
        Some(e) => e,
        None => cx.new(|cx| {
            TextField::new(theme, cx)
                .size(FieldSize::Lg)
                .placeholder("Nombre del proyecto")
        }),
    };
    let disabled = match disabled_opt {
        Some(e) => e,
        None => cx.new(|cx| {
            TextField::new(theme, cx)
                .with_text("Deshabilitado")
                .disabled(true)
        }),
    };
    let validated = match validated_opt {
        Some(e) => e,
        None => {
            let entity = cx.new(|cx| TextField::new(theme, cx).placeholder("feat/lote-2"));
            cx.subscribe(&entity, |g, field, ev: &TextFieldEvent, cx| {
                if *ev == TextFieldEvent::Changed && !field.read(cx).is_blank() {
                    field.update(cx, |f, cx| f.set_invalid(false, cx));
                    g.state::<State>().validated_error = None;
                    cx.notify();
                }
            })
            .detach();
            entity
        }
    };

    if last_theme != Some(theme) {
        lg.update(cx, |f, cx| f.set_theme(theme, cx));
        disabled.update(cx, |f, cx| f.set_theme(theme, cx));
        validated.update(cx, |f, cx| f.set_theme(theme, cx));
    }

    let validated_error = {
        let st = g.state::<State>();
        st.lg = Some(lg.clone());
        st.disabled = Some(disabled.clone());
        st.validated = Some(validated.clone());
        st.last_theme = Some(theme);
        st.validated_error.clone()
    };

    let d = &g.demo;
    let w = 320.0_f32.min(p.width - 48.0);
    let cell = |label: &'static str, f: &Entity<TextField>| {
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
        .child(cell(p.tr("Con valor", "With a value"), &d.tf_name))
        .child(cell(
            p.tr(
                "Placeholder · bórralo todo: error en vivo",
                "Placeholder · clear it: live error",
            ),
            &d.tf_empty,
        ))
        .child(cell("set_error(Some(..))", &d.tf_error))
        .child(cell(
            p.tr(
                "set_invalid(true) · solo borde",
                "set_invalid(true) · border only",
            ),
            &d.tf_invalid,
        ))
        .child(cell(
            p.tr("disabled(true) · 0.38", "disabled(true) · 0.38"),
            &disabled,
        ));

    let variants = p
        .row(24.0)
        .child(cell(
            p.tr("monospace(true) · elipsis", "monospace(true) · ellipsis"),
            &d.tf_mono,
        ))
        .child(cell("password(true)", &d.tf_secret))
        .child(cell("read_only(true)", &d.tf_frozen))
        .child(cell("size(FieldSize::Lg) · 44 px", &lg))
        .child(cell("TextArea::area · lines(2, 5)", &d.ta_notes));

    let validate_btn = Button::tonal("tf-shake-btn", &p.t, p.tr("Validar", "Validate")).on_click({
        let this = p.this.clone();
        let field = validated.clone();
        move |_, _, cx| {
            let blank = field.read(cx).is_blank();
            if blank {
                field.update(cx, |f, cx| {
                    f.set_invalid(true, cx);
                    f.trigger_shake(cx);
                });
                this.update(cx, |g, cx| {
                    let msg: SharedString = g
                        .lang
                        .t("El nombre es obligatorio.", "Name is required.")
                        .into();
                    g.state::<State>().validated_error = Some(msg);
                    cx.notify();
                });
            } else {
                field.update(cx, |f, cx| f.set_invalid(false, cx));
                this.update(cx, |g, cx| {
                    g.state::<State>().validated_error = None;
                    cx.notify();
                });
            }
        }
    });

    let field_demo = div()
        .w(px(w))
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            Field::new("tf-field-demo", &p.t, validated.clone())
                .label(p.tr("Nombre de la rama", "Branch name"))
                .hint(p.tr(
                    "Pulsa Validar vacío para probar la sacudida (±5 px, 300 ms). Soporta Ctrl+Z / Ctrl+Y.",
                    "Click Validate while empty to trigger the error shake (±5 px, 300 ms). Supports Ctrl+Z / Ctrl+Y.",
                ))
                .required(true)
                .error(validated_error),
        )
        .child(div().flex().flex_row().items_center().gap(px(12.0)).child(validate_btn));

    p.section_page(
        p.tr(
            "El único campo de texto del kit: IME, portapapeles, selección, deshacer/rehacer agrupado (Ctrl+Z / Ctrl+Y / Ctrl+Shift+Z), sacudida de error y elipsis al perder el foco. TextArea es el mismo tipo en multilínea; Field añade etiqueta, asterisco obligatorio y mensaje de ayuda o error.",
            "The kit's only text input: IME, clipboard, selection, grouped undo/redo (Ctrl+Z / Ctrl+Y / Ctrl+Shift+Z), error shake and an ellipsis when it loses focus. TextArea is the same type, multi-line; Field adds label, required marker and helper/error text.",
        ),
        vec![
            p.example(p.tr("Estados", "States"), None, basics, Some("text-field")),
            p.example(
                p.tr("Variantes y tamaños", "Variants & sizes"),
                None,
                variants,
                Some("text-field-variants"),
            ),
            p.example(
                p.tr("Field · validación y sacudida", "Field · validation & shake"),
                Some(p.tr(
                    "Ctrl+Z deshace y Ctrl+Y / Ctrl+Shift+Z rehace con coalescencia por intención (Typing, Backspace, DeleteForward) y commits IME atómicos.",
                    "Ctrl+Z undoes and Ctrl+Y / Ctrl+Shift+Z redoes with intent coalescing (Typing, Backspace, DeleteForward) and atomic IME commits.",
                )),
                field_demo,
                Some("text-field-field"),
            ),
        ],
    )
}

/// `--open`: focuses the first field.
pub fn open(g: &mut Gallery, window: &mut Window, cx: &mut Context<Gallery>) {
    g.demo.tf_name.read(cx).focus(window);
}
