//! Snippets of the `chat-background` page (compile-checked; see `snippets/mod.rs`).

use std::time::Duration;

use gpui::{div, prelude::*, px};
use mk_theme::Theme;
use mk_ui::{
    ChatBackground, ChatBackgroundOptions, ChatBackgroundPreset, ChatBackgroundVariant,
};

fn chat_background(theme: &Theme) -> impl IntoElement {
    // [chat-background]
    div()
        .relative()
        .h(px(288.0))
        .child(ChatBackground::new("chat-bg", theme).energy(0.4))
        .child(div()) // the chat, on top
    // [/]
}

fn chat_background_configured(theme: &Theme) -> impl IntoElement {
    // [chat-background-configured]
    ChatBackground::new("chat-bg", theme)
        .variant(ChatBackgroundVariant::Aurora)
        .preset(ChatBackgroundPreset::Night)
        .colors([mk_theme::rgb(0x6750A4), mk_theme::rgb(0xFFB4A9)])
        .blobs(4)
        .speed(0.6)
        .interactive(true)
    // [/]
}

fn chat_background_options(theme: &Theme) -> impl IntoElement {
    // [chat-background-options]
    // Everything the web exposes, in one value (`ChatBackgroundOptions`, all fields `Option`).
    let options = ChatBackgroundOptions {
        variant: Some(ChatBackgroundVariant::Mesh),
        preset: Some(ChatBackgroundPreset::Calm),
        blobs: Some(4),
        size: Some(900.0),
        blur: Some(0.6),
        intensity: Some(1.2),
        speed: Some(0.8),
        grain: Some(true),
        grain_strength: Some(0.25),
        saturate: Some(170.0),
        opacity: Some(0.95),
        lean: Some(40.0),
        pattern_gap: Some(24.0),
        pattern_size: Some(1.2),
        surface: Some(mk_theme::rgb(0x101418)),
        fade_duration: Some(Duration::from_millis(900)),
        change_duration: Some(Duration::from_millis(600)),
        ..Default::default()
    };
    ChatBackground::new("chat-bg", theme).options(options)
    // [/]
}

fn chat_background_live(theme: &Theme, energy: f32, paused: bool) -> impl IntoElement {
    // [chat-background-live]
    // The host owns the values; each render passes them in and the state (keyed by the id) keeps
    // the orbit where it was, so moving a slider changes the background in place.
    ChatBackground::new("chat-bg", theme)
        .energy(energy)
        .paused(paused)
        .color(1, mk_theme::rgb(0xFF9A62))
        .color(2, mk_theme::rgb(0x2F7DE1))
    // [/]
}
