//! Snippets of the `toast` page (compile-checked; see `snippets/mod.rs`).

use std::time::Duration;

use gpui::{AppContext, Context, Entity, IntoElement, ParentElement, Render, Window, div};
use mk_theme::Theme;
use mk_ui::{Icon, Toast, ToastPlacement, Toaster};

struct Host {
    toaster: Entity<Toaster>,
}

impl Render for Host {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div().child(self.toaster.clone())
    }
}

fn toast_examples(theme: &Theme, cx: &mut gpui::App) {
    // [toast]
    let toaster = cx.new(|cx| Toaster::new(*theme, cx).with_placement(ToastPlacement::TopRight));

    toaster.update(cx, |t, cx| {
        t.push(
            Toast::success("Archivo guardado")
                .description("Se sincronizó con el workspace.")
                .action("Deshacer", |_, _| {}),
            cx,
        );
        t.push(
            Toast::warning("Espacio bajo")
                .icon(Icon::Attention)
                .duration(Duration::from_secs(6)),
            cx,
        );
        t.push(Toast::info("Sincronizando").persistent(), cx);
    });
    // [/]
}
