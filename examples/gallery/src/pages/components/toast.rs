//! toast page: the web deck (top centre, peeking stack, hover to spread, swipe / wheel up to
//! dismiss), toasts that grow out of their button, tones, actions and persistent toasts.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{AnyElement, Bounds, Context, Entity, Pixels, Window, canvas, div, prelude::*, px};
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
    pub pushed: u32,
    /// Where the "from its button" trigger was last painted (the toast's origin).
    pub origin: Rc<Cell<Option<Bounds<Pixels>>>>,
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

#[expect(
    clippy::too_many_lines,
    reason = "one page, one example per toast function"
)]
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
    let origin_cell = state.origin.clone();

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

    // A toast that grows out of the button that launched it.
    let origin_msg = p.tr("Enlace copiado", "Link copied");
    let origin_btn = {
        let toaster = toaster.clone();
        let cell = origin_cell.clone();
        let track = origin_cell;
        div()
            .relative()
            .child(
                Button::new(
                    "toast-trigger-origin",
                    &t,
                    p.tr("Desde su botón", "From its button"),
                    ButtonKind::Primary,
                )
                .icon(Icon::Copy)
                .on_click(move |_, _, cx| {
                    let mut toast = Toast::new(origin_msg);
                    if let Some(bounds) = cell.get() {
                        toast = toast.origin(bounds);
                    }
                    toaster.update(cx, |t, cx| {
                        t.push(toast, cx);
                    });
                }),
            )
            .child(
                canvas(move |b, _, _| track.set(Some(b)), |_, (), _, _| {})
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
            )
    };

    let this_action = p.this.clone();
    let toaster_action = toaster.clone();
    let action_label = p.tr("Deshacer", "Undo");
    let action_msg = p.tr("Elemento archivado", "Item archived");
    let action_btn = Button::new(
        "toast-trigger-action",
        &t,
        p.tr("Con acción", "With action"),
        ButtonKind::Secondary,
    )
    .icon(Icon::Archive)
    .on_click(move |_, _, cx| {
        let this = this_action.clone();
        let toast = Toast::new(action_msg).action(action_label, move |_, cx| {
            this.update(cx, |g, cx| {
                g.state::<ToastPageState>().undo_count += 1;
                cx.notify();
            });
        });
        toaster_action.update(cx, |t, cx| {
            t.push(toast, cx);
        });
    });

    let toaster_persist = toaster.clone();
    let persist_msg = p.tr("Sincronización en curso", "Sync in progress");
    let persist_btn = Button::new(
        "toast-trigger-persistent",
        &t,
        p.tr("Persistente (duration 0)", "Persistent (duration 0)"),
        ButtonKind::Outlined,
    )
    .on_click(move |_, _, cx| {
        let toast = Toast::info(persist_msg).duration(Duration::ZERO);
        toaster_persist.update(cx, |t, cx| {
            t.push(toast, cx);
        });
    });

    // Six in a row: the deck keeps five live and three drawn.
    let this_burst = p.this.clone();
    let toaster_burst = toaster.clone();
    let burst_label = p.tr("Notificación", "Notification");
    let burst_btn = Button::new(
        "toast-trigger-burst",
        &t,
        p.tr("Lanzar 6 (máx. 5 vivos)", "Push 6 (max 5 live)"),
        ButtonKind::Outlined,
    )
    .on_click(move |_, _, cx| {
        let base = this_burst.update(cx, |g, _| {
            let s = g.state::<ToastPageState>();
            s.pushed += 6;
            s.pushed
        });
        toaster_burst.update(cx, |t, cx| {
            for i in 0..6 {
                t.push(
                    Toast::neutral(format!("{burst_label} {}", base - 5 + i)),
                    cx,
                );
            }
        });
    });

    let toaster_dismiss = toaster.clone();
    let dismiss_btn =
        GhostButton::new("toast-dismiss-all", &t, p.tr("Cerrar todos", "Dismiss all"))
            .icon(Icon::Close)
            .on_click(move |_, _, cx| {
                toaster_dismiss.update(cx, |t, cx| t.dismiss_all(cx));
            });
    let toaster_clear = toaster.clone();
    let clear_btn = GhostButton::new("toast-clear", &t, p.tr("Vaciar (clear)", "Clear")).on_click(
        move |_, _, cx| {
            toaster_clear.update(cx, |t, cx| t.clear(cx));
        },
    );

    let placement_picker = SegmentedControl::new(
        "toast-placement",
        &t,
        [
            p.tr("Arriba (web)", "Top (web)"),
            p.tr("Arriba dcha.", "Top right"),
            p.tr("Abajo", "Bottom"),
            p.tr("Abajo dcha.", "Bottom right"),
        ],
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

    let row = || {
        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(8.0))
    };

    let live = div()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(row().child(origin_btn).child(action_btn).child(persist_btn))
        .child(
            row()
                .child(push_btn(
                    "toast-trigger-success",
                    "Success",
                    Toast::new(p.tr("Cambios guardados", "Changes saved")),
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
                ))
                .child(push_btn(
                    "toast-trigger-neutral",
                    "Neutral",
                    Toast::neutral(p.tr("Copiado al portapapeles", "Copied to clipboard")),
                ))
                .child(push_btn(
                    "toast-trigger-noicon",
                    p.tr("Sin icono", "No icon"),
                    Toast::new(p.tr("Preferencias aplicadas", "Preferences applied"))
                        .show_icon(false),
                )),
        )
        .child(
            row()
                .child(burst_btn)
                .child(dismiss_btn)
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
                .child(p.caption(p.tr(
                    "Posición (la del web es arriba al centro; el resto son extras de escritorio)",
                    "Placement (the web's is top centre; the rest are desktop extras)",
                )))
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
            &Toast::new(p.tr("Proyecto compilado", "Build succeeded")),
        ))
        .child(Toast::card(
            &t,
            &Toast::error(p.tr("Error al publicar", "Failed to publish"))
                .action(p.tr("Reintentar", "Retry"), |_, _| {}),
        ))
        .child(Toast::card(
            &t,
            &Toast::info(p.tr("Actualización descargada", "Update downloaded")),
        ))
        .child(Toast::card(
            &t,
            &Toast::neutral(p.tr("Notificación neutra (sin icono)", "Neutral (no icon)")),
        ))
        .child(Toast::card(
            &t,
            &Toast::warning(p.tr(
                "El certificado caduca en 3 días",
                "Certificate expires in 3 days",
            ))
            .description(p.tr(
                "Extra de escritorio: tono y descripción.",
                "Desktop extra: tone and description.",
            )),
        ));

    p.section_page(
        p.tr(
            "La pila del web arriba al centro, por encima de los diálogos: los toasts viejos asoman 16 px debajo, 5 % más pequeños (3 visibles, 5 vivos). Al pasar el ratón la pila se despliega y los temporizadores se pausan; al salir se recoge a los 150 ms. Entra bajando 12 px o creciendo desde su botón, con las letras subiendo una a una; sale subiendo 24 px. Se descarta deslizando hacia arriba 48 px, con la rueda (80 px), con su cierre o con su acción.",
            "The web deck at the top centre, above dialogs: older toasts peek 16 px below, 5 % smaller (3 drawn, 5 live). Hovering spreads the deck and pauses the timers; leaving folds it after 150 ms. Toasts drop in 12 px or grow out of their button, letters rising one by one; they leave 24 px up. Dismiss by swiping up 48 px, the wheel (80 px), the close button or the action.",
        ),
        vec![
            p.example(
                p.tr("Toaster en vivo", "Live toaster"),
                Some(p.tr(
                    "«Desde su botón» usa `Toast::origin`. Lanza varios, pasa el ratón por la pila y desliza uno hacia arriba o gira la rueda sobre él.",
                    "\"From its button\" uses `Toast::origin`. Push a few, hover the deck, then swipe one up or turn the wheel over it.",
                )),
                live,
                Some("toast"),
            ),
            p.example(
                p.tr("Tarjetas estáticas (Toast::card)", "Static cards (Toast::card)"),
                Some(p.tr(
                    "Tonos del web (success por defecto, error, info, neutral sin icono) y el extra warning.",
                    "Web tones (success by default, error, info, neutral without icon) and the warning extra.",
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
            Toast::info("Nueva versión disponible")
                .id("open-toast-1")
                .persistent(),
            cx,
        );
        t.push(
            Toast::new("Cambios guardados")
                .id("open-toast-2")
                .action("Deshacer", |_, _| {})
                .persistent(),
            cx,
        );
    });
}
