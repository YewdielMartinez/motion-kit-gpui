//! Snippets of the `chat` page (compile-checked; see `snippets/mod.rs`).

use std::time::Duration;

use gpui::{Context, Entity, IntoElement, div, prelude::*, px};
use mk_theme::{Theme, rgb};
use mk_ui::{
    Chat, ChatBackground, ChatColors, ChatConfirmButton, ChatEvent, ChatMetrics, ChatRole, VoiceAura,
    VoiceAuraColors,
};

use super::Settings;

fn chat(theme: Theme, cx: &mut Context<Settings>) -> Entity<Chat> {
    // [chat]
    let chat = cx.new(|cx| {
        Chat::new("chat", theme, cx)
            .placeholder("Escribe un mensaje…")
            .thinking_label("Pensando…")
            .mic(true)
    });
    // The app owns the conversation: `Send` carries the text, then `add` / `pending` / `reply`.
    cx.subscribe(&chat, |_view: &mut Settings, chat, event: &ChatEvent, cx| match event {
        ChatEvent::Send { text } => {
            let text = text.clone();
            chat.update(cx, |chat, cx| {
                chat.add(ChatRole::User, text, cx);
                chat.pending(cx);
            });
            cx.spawn(async move |_this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(900))
                    .await;
                let _ = chat.update(cx, |chat, cx| {
                    chat.reply("Anotado en tu lista de hoy.", cx);
                    chat.confirm(
                        "¿Borro la tarea seleccionada?",
                        vec![
                            ChatConfirmButton::primary("Borrar"),
                            ChatConfirmButton::text("Cancelar"),
                        ],
                        cx,
                    );
                });
            })
            .detach();
        }
        ChatEvent::Mic => {
            let on = !chat.read(cx).is_recording();
            chat.update(cx, |chat, cx| chat.set_recording(on, cx));
        }
        ChatEvent::Confirm { .. } => {}
    })
    .detach();
    // [/]
    chat
}

fn chat_colors(theme: Theme, cx: &mut Context<Settings>) -> Entity<Chat> {
    // [chat-colors]
    // Every colour the chat paints; only the ones set here are pinned across theme changes.
    let colors = ChatColors::themed(&theme)
        .user_bg(rgb(0x1D4ED8))
        .user_fg(rgb(0xFFFFFF))
        .assistant_bg(rgb(0xFFFFFF))
        .assistant_fg(rgb(0x1F2328))
        .placeholder(rgb(0x6E7781))
        .action_bg(rgb(0x1D4ED8))
        .action_fg(rgb(0xFFFFFF))
        .focus_ring(rgb(0x005EEB));
    cx.new(|cx| Chat::new("chat", theme, cx).colors(colors))
    // [/]
}

fn chat_metrics(theme: Theme, cx: &mut Context<Settings>) -> Entity<Chat> {
    // [chat-metrics]
    // Sizes are px; the composer's line height is 1.3× its font size.
    let metrics = ChatMetrics {
        radius: 28.0,
        bubble_radius: 22.0,
        bubble_pad_x: 18.0,
        bubble_pad_y: 12.0,
        bubble_font_size: 15.0,
        bubble_line_height: 20.0,
        composer_min_height: 56.0,
        composer_font_size: 20.0,
        action_size: 56.0,
        action_icon_size: 20.0,
        ..ChatMetrics::default()
    };
    cx.new(|cx| Chat::new("chat", theme, cx).metrics(metrics))
    // [/]
}

fn chat_full(theme: Theme, cx: &mut Context<Settings>) -> impl IntoElement {
    // [chat-full]
    // The chat, its living background and the voice aura, stacked as in the web demo.
    let aura = VoiceAuraColors::new(rgb(0x3987E5), rgb(0x9085E9), rgb(0xE87BA4));
    let chat = cx.new(|cx| Chat::new("chat", theme, cx).mic(true));
    div()
        .relative()
        .h(px(544.0))
        .rounded(px(40.0))
        .overflow_hidden()
        .child(ChatBackground::new("chat-bg", &theme).energy(0.4))
        .child(VoiceAura::new("chat-aura", &theme).height(0.48).colors(aura))
        .child(chat)
    // [/]
}
