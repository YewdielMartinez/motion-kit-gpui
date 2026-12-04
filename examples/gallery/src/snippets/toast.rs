//! Snippets of the `toast` page (compile-checked; see `snippets/mod.rs`).

use std::time::Duration;

use gpui::{
    AppContext, Bounds, Context, Entity, IntoElement, ParentElement, Render, Window, div, point,
    px, size,
};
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
    // Top centre by default (the web's place); `with_placement` moves it.
    let toaster = cx.new(|cx| Toaster::new(*theme, cx).with_dismiss_label("Cerrar"));
    let _corner = ToastPlacement::TopRight;
    // The trigger's bounds, measured when it was painted (a `canvas` around it).
    let button = Bounds::new(point(px(40.0), px(300.0)), size(px(120.0), px(36.0)));

    toaster.update(cx, |t, cx| {
        // Grows out of its button; the action runs and closes the toast.
        t.push(
            Toast::new("Archivo guardado")
                .origin(button)
                .action("Deshacer", |_, _| {}),
            cx,
        );
        t.push(
            Toast::warning("Espacio bajo")
                .icon(Icon::Attention)
                .duration(Duration::from_secs(6)),
            cx,
        );
        // `Duration::ZERO` keeps it until dismissed; neutral toasts have no icon.
        t.push(Toast::neutral("Sincronizando").duration(Duration::ZERO), cx);
    });
    // [/]
}
