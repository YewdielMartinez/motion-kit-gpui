//! notification-stack page: the web local notification deck (overlapping tonal cards, click/hover
//! to open, disclosure, pausable auto-dismiss, actions and tones).

use std::time::Duration;

use gpui::{AnyElement, Context, Entity, Window, div, prelude::*, px};
use mk_theme::Theme;
use mk_ui::{
    Button, ButtonSize, NotificationDirection, NotificationItem, NotificationStack,
    NotificationTone, SegmentedControl,
};

use crate::app::Gallery;
use crate::pages::P;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Message {
    Intro,
    Added,
    Cleared,
    Restored,
    Down,
    Up,
    Side,
    Action,
}

pub struct NotificationStackPageState {
    stack: Option<Entity<NotificationStack>>,
    preview: Option<Entity<NotificationStack>>,
    last_theme: Option<Theme>,
    direction: NotificationDirection,
    serial: u32,
    message: Message,
}

impl Default for NotificationStackPageState {
    fn default() -> Self {
        Self {
            stack: None,
            preview: None,
            last_theme: None,
            direction: NotificationDirection::Down,
            serial: 0,
            message: Message::Intro,
        }
    }
}

fn initial_items(p: &P) -> Vec<NotificationItem> {
    vec![
        NotificationItem::new("invite", p.tr("Tu equipo está listo", "Your team is ready"))
            .description(p.tr(
                "Ana se unió a Espacio personal.",
                "Ana joined Personal space.",
            ))
            .persistent()
            .action_only(p.tr("Ver equipo", "View team")),
        NotificationItem::new("saved", p.tr("Cambios guardados", "Changes saved"))
            .description(p.tr("Todo está sincronizado.", "Everything is in sync."))
            .tone(NotificationTone::Success)
            .persistent(),
    ]
}

fn preview_items(p: &P) -> Vec<NotificationItem> {
    vec![
        NotificationItem::new("tone-neutral", p.tr("Aviso neutral", "Neutral notice"))
            .description(p.tr("Marca ↗ y superficie surface_2.", "↗ mark on surface_2."))
            .persistent(),
        NotificationItem::new("tone-success", p.tr("Guardado", "Saved"))
            .description(p.tr("Marca ✓ con accent_soft.", "✓ mark on accent_soft."))
            .tone(NotificationTone::Success)
            .persistent(),
        NotificationItem::new("tone-error", p.tr("Falló la publicación", "Publish failed"))
            .description(p.tr(
                "Marca ! con el color de error.",
                "! mark in the error color.",
            ))
            .tone(NotificationTone::Error)
            .persistent(),
        NotificationItem::new("tone-info", p.tr("Nueva versión", "New version"))
            .description(p.tr("Marca ↗ informativa.", "Informative ↗ mark."))
            .tone(NotificationTone::Info)
            .persistent()
            .action_only(p.tr("Revisar", "Review")),
    ]
}

impl NotificationStackPageState {
    fn ensure_stack(
        &mut self,
        theme: Theme,
        items: Vec<NotificationItem>,
        this: Entity<Gallery>,
        cx: &mut Context<Gallery>,
    ) -> Entity<NotificationStack> {
        if let Some(existing) = &self.stack {
            return existing.clone();
        }
        let direction = self.direction;
        let on_action = this;
        let entity = cx.new(|_| {
            NotificationStack::new(theme)
                .id("notification-stack-demo")
                .direction(direction)
                .items(items)
                .on_action(move |_, cx| {
                    let this = on_action.clone();
                    this.update(cx, |g, cx| {
                        g.state::<NotificationStackPageState>().message = Message::Action;
                        cx.notify();
                    });
                })
        });
        self.stack = Some(entity.clone());
        entity
    }

    fn ensure_preview(
        &mut self,
        theme: Theme,
        items: Vec<NotificationItem>,
        cx: &mut Context<Gallery>,
    ) -> Entity<NotificationStack> {
        if let Some(existing) = &self.preview {
            return existing.clone();
        }
        let entity = cx.new(|_| {
            NotificationStack::new(theme)
                .id("notification-stack-tones")
                .expanded(true)
                .items(items)
        });
        self.preview = Some(entity.clone());
        entity
    }
}

fn message_text(p: &P, message: Message) -> &'static str {
    match message {
        Message::Intro => p.tr(
            "Toca la pila para abrirla. El tiempo se pausa al pasar el puntero o al enfocar sus controles.",
            "Tap the stack to open it. The timer pauses on hover or when its controls take focus.",
        ),
        Message::Added => p.tr(
            "Este aviso se retira en 6,5 s. Pasa el puntero para pausarlo.",
            "This notice leaves after 6.5 s. Hover it to pause.",
        ),
        Message::Cleared => p.tr(
            "Bandeja vacía. Añade un aviso para empezar de nuevo.",
            "Empty tray. Add a notice to start again.",
        ),
        Message::Restored => p.tr("Tus novedades están de vuelta.", "Your news is back."),
        Message::Down => p.tr("La pila se abre hacia abajo.", "The stack opens downwards."),
        Message::Up => p.tr(
            "La pila crece hacia arriba desde su base.",
            "The stack grows upwards from its floor.",
        ),
        Message::Side => p.tr(
            "La pila se reparte hacia el lado.",
            "The stack spreads out sideways.",
        ),
        Message::Action => p.tr(
            "Vista abierta en esta demostración.",
            "View opened in this demo.",
        ),
    }
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    cx: &mut Context<Gallery>,
) -> AnyElement {
    let theme = p.t;
    let t = &theme;
    let this = p.this.clone();
    let state = g.state::<NotificationStackPageState>();
    if state.last_theme != Some(theme) {
        if let Some(stack) = &state.stack {
            stack.update(cx, |stack, cx| stack.set_theme(theme, cx));
        }
        if let Some(preview) = &state.preview {
            preview.update(cx, |stack, cx| stack.set_theme(theme, cx));
        }
        state.last_theme = Some(theme);
    }
    let stack = state.ensure_stack(theme, initial_items(p), this.clone(), cx);
    let preview = state.ensure_preview(theme, preview_items(p), cx);
    let direction = state.direction;
    let message = state.message;

    let add = {
        let this = this.clone();
        let stack = stack.clone();
        let title = p.tr("Una nueva versión", "A new version");
        let description = p.tr(
            "El archivo ya está listo para revisar.",
            "The file is ready to review.",
        );
        let action = p.tr("Revisar", "Review");
        Button::tonal("ns-add", t, p.tr("+ Añadir aviso", "+ Add notice"))
            .size(ButtonSize::Sm)
            .on_click(move |_, _, cx| {
                let serial = this.update(cx, |g, _| {
                    let state = g.state::<NotificationStackPageState>();
                    state.serial += 1;
                    state.message = Message::Added;
                    state.serial
                });
                stack.update(cx, |stack, cx| {
                    stack.push(
                        NotificationItem::new(format!("new-{serial}"), title)
                            .description(description)
                            .duration(Duration::from_millis(6500))
                            .action_only(action),
                        cx,
                    );
                });
                this.update(cx, |_, cx| cx.notify());
            })
    };
    let clear = {
        let this = this.clone();
        let stack = stack.clone();
        Button::ghost("ns-clear", t, p.tr("Limpiar", "Clear"))
            .size(ButtonSize::Sm)
            .on_click(move |_, _, cx| {
                stack.update(cx, |stack, cx| stack.clear(cx));
                this.update(cx, |g, cx| {
                    g.state::<NotificationStackPageState>().message = Message::Cleared;
                    cx.notify();
                });
            })
    };
    let restore = {
        let this = this.clone();
        let stack = stack.clone();
        let items = initial_items(p);
        Button::ghost("ns-restore", t, p.tr("Restaurar", "Restore"))
            .size(ButtonSize::Sm)
            .on_click(move |_, _, cx| {
                let items = items.clone();
                stack.update(cx, |stack, cx| stack.set_items(items, cx));
                this.update(cx, |g, cx| {
                    g.state::<NotificationStackPageState>().message = Message::Restored;
                    cx.notify();
                });
            })
    };
    let direction_ix = match direction {
        NotificationDirection::Down => 0,
        NotificationDirection::Up => 1,
        NotificationDirection::Side => 2,
    };
    let direction_picker = SegmentedControl::new(
        "ns-direction",
        t,
        [
            p.tr("Abajo", "Down"),
            p.tr("Arriba", "Up"),
            p.tr("Lado", "Side"),
        ],
    )
    .selected(direction_ix)
    .on_change({
        let stack = stack.clone();
        move |index, _, cx| {
            let direction = match index {
                1 => NotificationDirection::Up,
                2 => NotificationDirection::Side,
                _ => NotificationDirection::Down,
            };
            stack.update(cx, |stack, cx| stack.set_direction(direction, cx));
            this.update(cx, |g, cx| {
                let state = g.state::<NotificationStackPageState>();
                state.direction = direction;
                state.message = match direction {
                    NotificationDirection::Down => Message::Down,
                    NotificationDirection::Up => Message::Up,
                    NotificationDirection::Side => Message::Side,
                };
                cx.notify();
            });
        }
    });

    let demo = div()
        .w_full()
        .max_w(px(520.0))
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .child(add)
                .child(clear)
                .child(restore)
                .child(direction_picker),
        )
        .child(
            div()
                .id("ns-slot")
                .w_full()
                .h(px(330.0))
                .p(px(10.0))
                .rounded(px(24.0))
                .bg(t.colors.surface_1)
                .overflow_y_scroll()
                .flex()
                .justify_center()
                .child(stack),
        )
        .child(p.caption(message_text(p, message)));

    let tones = div()
        .w_full()
        .max_w(px(520.0))
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(preview);

    p.section_page(
        p.tr(
            "Bandeja local de notificaciones: tarjetas superpuestas que asoman 12 px (18 al pasar el puntero), 4,5 % más pequeñas por capa; se abren al pulsar o con el botón de recuento, con la altura animada, y cada aviso se retira solo a los 6 s salvo que el puntero lo pause.",
            "Local notification deck: overlapping cards that peek 12 px (18 on hover), 4.5 % smaller per layer; they open on click or through the count disclosure with an animated height, and each notice dismisses itself after 6 s unless the pointer pauses it.",
        ),
        vec![
            p.example(
                p.tr("Demo interactiva", "Interactive demo"),
                Some(p.tr(
                    "Añade avisos con acción, vacía la bandeja o restaura las novedades; cambia la dirección de apertura.",
                    "Add notices with an action, empty the tray or restore the news; change the opening direction.",
                )),
                demo,
                Some("notification-stack"),
            ),
            p.example(
                p.tr("Tonos abiertos", "Open tones"),
                Some(p.tr(
                    "La misma pila abierta: neutral, success, error e info con su marca y su color.",
                    "The same deck open: neutral, success, error and info with their mark and color.",
                )),
                tones,
                None,
            ),
        ],
    )
}
