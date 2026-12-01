//! toast page.

use gpui::{AnyElement, Context, Entity, Window, div, prelude::*, px};
use mk_theme::Theme;
use mk_ui::{
    Button, ButtonKind, GhostButton, Icon, SegmentedControl, Toast, ToastPlacement, Toaster,
};

use crate::app::Gallery;
use crate::pages::P;

#[derive(Default)]
pub struct ToastPageState {
    pub toaster: Option<Entity<Toaster>>,
    pub placement: ToastPlacement,
    pub last_theme: Option<Theme>,
    pub undo_count: u32,
}

impl ToastPageState {
    fn ensure_toaster(&mut self, theme: Theme, cx: &mut Context<Gallery>) -> Entity<Toaster> {
        let placement = self.placement;
        match &self.toaster {
            Some(existing) => {
                if self.last_theme != Some(theme) {
                    existing.update(cx, |t, cx| t.set_theme(theme, cx));
                    self.last_theme = Some(theme);
                }
                existing.clone()
            }
            None => {
                let entity = cx.new(|cx| Toaster::new(theme, cx).with_placement(placement));
                self.toaster = Some(entity.clone());
                self.last_theme = Some(theme);
                entity
            }
        }
    }
}

const PLACEMENTS: [ToastPlacement; 4] = [
    ToastPlacement::TopCenter,
    ToastPlacement::TopRight,
    ToastPlacement::BottomCenter,
    ToastPlacement::BottomRight,
];

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = p.t;
    let state = g.state::<ToastPageState>();
    let toaster = state.ensure_toaster(t, cx);
    let placement = state.placement;
    let undo_count = state.undo_count;

    let placement_ix = PLACEMENTS
        .iter()
        .position(|&pl| pl == placement)
        .unwrap_or(0);

    let push_btn = |id: &'static str, label: &'static str, toast: Toast| {
        let toaster = toaster.clone();
        Button::new(id, &t, label, ButtonKind::Tonal).on_click(move |_, _, cx| {
            let toast = toast.clone();
            toaster.update(cx, |t, cx| {
                t.push(toast, cx);
            });
        })
    };

    let this_action = p.this.clone();
    let toaster_action = toaster.clone();
    let action_label = p.tr("Deshacer", "Undo");
    let action_msg = p.tr("Elemento archivado", "Item archived");
    let action_desc = p.tr(
        "Puedes revertir esta acción.",
        "You can revert this action.",
    );
    let action_btn = Button::new(
        "toast-trigger-action",
        &t,
        p.tr("Con acción", "With action"),
        ButtonKind::Secondary,
    )
    .icon(Icon::Archive)
    .on_click(move |_, _, cx| {
        let this = this_action.clone();
        let toast = Toast::success(action_msg).description(action_desc).action(
            action_label,
            move |_, cx| {
                this.update(cx, |g, cx| {
                    g.state::<ToastPageState>().undo_count += 1;
                    cx.notify();
                });
            },
        );
        toaster_action.update(cx, |t, cx| {
            t.push(toast, cx);
        });
    });

    let toaster_persist = toaster.clone();
    let persist_msg = p.tr("Sincronización en curso", "Sync in progress");
    let persist_desc = p.tr(
        "No se cierra solo hasta que lo descartes.",
        "Stays open until dismissed.",
    );
    let persist_btn = Button::new(
        "toast-trigger-persistent",
        &t,
        p.tr("Persistente", "Persistent"),
        ButtonKind::Outlined,
    )
    .on_click(move |_, _, cx| {
        let toast = Toast::info(persist_msg)
            .description(persist_desc)
            .persistent();
        toaster_persist.update(cx, |t, cx| {
            t.push(toast, cx);
        });
    });

    let toaster_clear = toaster.clone();
    let clear_btn = GhostButton::new(
        "toast-dismiss-all",
        &t,
        p.tr("Descartar todo", "Dismiss all"),
    )
    .icon(Icon::Close)
    .on_click(move |_, _, cx| {
        toaster_clear.update(cx, |t, cx| t.dismiss_all(cx));
    });

    let placement_picker = SegmentedControl::new(
        "toast-placement",
        &t,
        ["TopCenter", "TopRight", "BottomCenter", "BottomRight"],
    )
    .selected(placement_ix)
    .on_change({
        let this = p.this.clone();
        let toaster = toaster.clone();
        move |ix, _, cx| {
            let next = PLACEMENTS[ix.min(PLACEMENTS.len() - 1)];
            this.update(cx, |g, cx| {
                g.state::<ToastPageState>().placement = next;
                cx.notify();
            });
            toaster.update(cx, |t, cx| t.set_placement(next, cx));
        }
    });

    let triggers = div()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .child(push_btn(
                    "toast-trigger-default",
                    "Default",
                    Toast::new(p.tr("Copiado al portapapeles", "Copied to clipboard")),
                ))
                .child(push_btn(
                    "toast-trigger-success",
                    "Success",
                    Toast::success(p.tr("Cambios guardados", "Changes saved")),
                ))
                .child(push_btn(
                    "toast-trigger-warning",
                    "Warning",
                    Toast::warning(p.tr(
                        "Poco espacio disponible en disco",
                        "Low disk space remaining",
                    )),
                ))
                .child(push_btn(
                    "toast-trigger-error",
                    "Error",
                    Toast::error(p.tr("No se pudo conectar", "Connection failed")),
                ))
                .child(push_btn(
                    "toast-trigger-info",
                    "Info",
                    Toast::info(p.tr("Nueva versión lista", "New update ready")),
                )),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .child(action_btn)
                .child(persist_btn)
                .child(clear_btn)
                .when(undo_count > 0, |d| {
                    d.child(p.caption(format!(
                        "{}: {undo_count}",
                        p.tr("Acciones deshechas", "Undone actions")
                    )))
                }),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(p.caption(p.tr("Posición en la ventana", "Viewport placement")))
                .child(placement_picker),
        )
        .child(div().absolute().size_0().child(toaster));

    let cards = div()
        .flex()
        .flex_col()
        .items_start()
        .gap(px(12.0))
        .child(Toast::card(
            &t,
            &Toast::new(p.tr("Notificación neutra", "Neutral notification")).icon(Icon::Info),
        ))
        .child(Toast::card(
            &t,
            &Toast::success(p.tr("Proyecto compilado", "Build succeeded"))
                .description(p.tr("42 pruebas pasaron sin avisos.", "42 tests passed cleanly."))
                .action(p.tr("Ver", "View"), |_, _| {}),
        ))
        .child(Toast::card(
            &t,
            &Toast::warning(p.tr(
                "El certificado caduca en 3 días",
                "Certificate expires in 3 days",
            )),
        ))
        .child(Toast::card(
            &t,
            &Toast::error(p.tr(
                "Error al publicar artefactos",
                "Failed to publish artifacts",
            ))
            .action(p.tr("Reintentar", "Retry"), |_, _| {}),
        ))
        .child(Toast::card(
            &t,
            &Toast::info(p.tr("Actualización descargada", "Update downloaded")).dismissible(false),
        ));

    p.section_page(
        p.tr(
            "Pila de notificaciones flotantes en capa diferida (priority 20). Entra con POP (250 ms), pausa el temporizador al pasar el ratón, se descarta arrastrando ±80 px o pulsando el cierre, y pide 0 frames en reposo.",
            "Deferred floating notification stack (priority 20). Enters with 250 ms POP, pauses countdown on hover, dismisses via ±80 px horizontal drag or close button, and requests 0 frames at rest.",
        ),
        vec![
            p.example(
                p.tr("Toaster en vivo y posición", "Live Toaster and placement"),
                Some(p.tr(
                    "Lanza varios tonos, pasa el ratón por encima para pausar o arrastra lateralmente para descartar.",
                    "Trigger tones, hover the stack to pause timers, or drag horizontally to dismiss.",
                )),
                triggers,
                Some("toast"),
            ),
            p.example(
                p.tr("Tarjetas estáticas (Toast::card)", "Static preview cards (Toast::card)"),
                Some(p.tr(
                    "Variantes de tono, descripción, acción inline y sin botón de cierre.",
                    "Tone variants, description, inline action, and non-dismissible state.",
                )),
                cards,
                None,
            ),
        ],
    )
}

/// `--open`: shows sample notifications in the live toaster.
pub fn open(g: &mut Gallery, _window: &mut Window, cx: &mut Context<Gallery>) {
    let theme = g.theme;
    let state = g.state::<ToastPageState>();
    let toaster = state.ensure_toaster(theme, cx);
    toaster.update(cx, |t, cx| {
        t.push(
            Toast::success("Cambios guardados")
                .id("open-toast-1")
                .description("Sincronizado con el workspace.")
                .action("Deshacer", |_, _| {})
                .persistent(),
            cx,
        );
        t.push(
            Toast::info("Nueva versión disponible")
                .id("open-toast-2")
                .persistent(),
            cx,
        );
    });
}
