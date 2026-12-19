//! Snippets of the `voice-message-bubble` page (compile-checked; see `snippets/mod.rs`).

use gpui::IntoElement;
use mk_theme::Theme;
use mk_ui::{VoiceDirection, VoiceMessageBubble, VoiceMessageStatus};

fn voice_message(theme: &Theme, position: f32, playing: bool) -> impl IntoElement {
    // [voice-message-bubble]
    VoiceMessageBubble::new("msg", theme)
        .direction(VoiceDirection::Outgoing)
        .author("Tú")
        .timestamp("10:43")
        .delivery(VoiceMessageStatus::Read)
        .peaks([0.2, 0.6, 0.9, 0.4])
        .position(position)
        .duration(6.0)
        .playing(playing)
        .on_toggle(|_, _| { /* la app reproduce o pausa */ })
        .on_seek(|_secs, _, _| { /* la app busca a `secs` */ })
    // [/]
}
