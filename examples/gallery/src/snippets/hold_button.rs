//! Snippets of the `hold_button` page (compile-checked; see `snippets/mod.rs`).

use gpui::IntoElement;
use mk_theme::Theme;
use mk_ui::HoldButton;

fn hold_button(theme: &Theme) -> impl IntoElement {
    // [hold-button]
    HoldButton::new("delete-account", theme, "Eliminar cuenta")
        .duration_ms(1400)
        .holding_label("Mantén pulsado…")
        .done_label("Cuenta eliminada")
        .on_confirm(|_cx| {
            /* borrar la cuenta */
        })
    // [/]
}
