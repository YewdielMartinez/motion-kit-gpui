//! Snippets of the `text_field` page (compile-checked; see `snippets/mod.rs`).

use gpui::{Context, Entity, IntoElement, prelude::*};
use mk_theme::Theme;
use mk_ui::{Field, FieldSize, TextArea, TextField, TextFieldEvent};

use super::Settings;

fn text_field(theme: Theme, cx: &mut Context<Settings>) -> Entity<TextField> {
    // [text-field]
    let name = cx.new(|cx| TextField::new(theme, cx).placeholder("Nombre del preset"));
    cx.subscribe(&name, |_view, field, event: &TextFieldEvent, cx| {
        if *event == TextFieldEvent::Changed {
            let blank = field.read(cx).is_blank();
            field.update(cx, |f, cx| f.set_error(blank.then_some("Obligatorio"), cx));
        }
    })
    .detach();
    // [/]
    name
}

fn text_field_variants(theme: Theme, cx: &mut Context<Settings>) -> Vec<Entity<TextField>> {
    // [text-field-variants]
    let path = cx.new(|cx| {
        TextField::new(theme, cx)
            .monospace(true)
            .with_text("C:\\src\\main.rs")
    });
    let secret = cx.new(|cx| TextField::new(theme, cx).password(true));
    let frozen = cx.new(|cx| {
        TextField::new(theme, cx)
            .read_only(true)
            .with_text("v0.1.0")
    });
    let large = cx.new(|cx| {
        TextField::new(theme, cx)
            .size(FieldSize::Lg)
            .placeholder("44 px en diálogos")
    });
    let disabled = cx.new(|cx| {
        TextField::new(theme, cx)
            .with_text("Bloqueado")
            .disabled(true)
    });
    let notes = cx.new(|cx| TextArea::area(theme, cx).placeholder("Nota").lines(2, 5));
    // [/]
    vec![path, secret, frozen, large, disabled, notes]
}

fn text_field_field(theme: Theme, cx: &mut Context<Settings>) -> impl IntoElement {
    // [text-field-field]
    let input = cx.new(|cx| TextField::new(theme, cx).placeholder("feat/lote-2"));
    input.update(cx, |f, cx| {
        f.set_invalid(true, cx);
        f.trigger_shake(cx);
    });
    Field::new("branch", &theme, input)
        .label("Nombre de la rama")
        .hint("Soporta deshacer/rehacer con Ctrl+Z / Ctrl+Y.")
        .required(true)
        .error(Some("El nombre es obligatorio."))
    // [/]
}
