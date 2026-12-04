//! Snippets of the `password_field` page (compile-checked; see `snippets/mod.rs`).

use gpui::{Context, Entity, prelude::*};
use mk_theme::Theme;
use mk_ui::{PasswordField, PasswordFieldEvent};

use super::Settings;

fn password_field(theme: Theme, cx: &mut Context<Settings>) -> Entity<PasswordField> {
    // [password-field]
    let field = cx.new(|cx| PasswordField::new("password", theme, cx).require_score(3));
    cx.subscribe(&field, |_view, _field, event: &PasswordFieldEvent, _cx| {
        let PasswordFieldEvent::Changed(result) = event;
        let _ = result; // result.score 0..=4, result.label, result.checks
    })
    .detach();
    // [/]
    field
}

fn password_field_variants(theme: Theme, cx: &mut Context<Settings>) -> Entity<PasswordField> {
    // [password-field-variants]
    let field = cx.new(|cx| PasswordField::new("clave", theme, cx).min_length(12));
    // [/]
    field
}
