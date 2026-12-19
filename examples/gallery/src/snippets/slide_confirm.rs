//! Snippets of the `slide_confirm` page (compile-checked; see `snippets/mod.rs`).

use std::time::Duration;

use gpui::{IntoElement, SharedString};
use mk_theme::Theme;
use mk_ui::SlideConfirm;

fn slide_confirm(theme: &Theme) -> impl IntoElement {
    // [slide-confirm]
    SlideConfirm::new("pay", theme)
        .label("Desliza para pagar")
        .loading_label("Procesando…")
        .success_label("Pagado")
        .error_label("Pago rechazado")
        .reset_after(Duration::from_millis(3200))
        .on_confirm(|cx| {
            // The returned task keeps the spinner until it settles (rejected = error).
            Some(cx.spawn(async move |cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(1400))
                    .await;
                Ok::<(), SharedString>(())
            }))
        })
    // [/]
}
