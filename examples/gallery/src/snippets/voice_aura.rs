//! Snippets of the `voice-aura` page (compile-checked; see `snippets/mod.rs`).

use gpui::{div, prelude::*, px};
use mk_theme::{Theme, rgb};
use mk_ui::{VoiceAura, VoiceAuraColors, VoiceAuraState};

fn voice_aura(theme: &Theme) -> impl IntoElement {
    // [voice-aura]
    // The container must be positioned and clip its corners; the aura is an absolute layer at the
    // bottom and never takes clicks.
    div().relative().overflow_hidden().h(px(320.0)).child(
        VoiceAura::new("aura", theme)
            .state(VoiceAuraState::Listening)
            .level(0.6)
            .speed(1.0)
            .expressiveness(0.6)
            .height(0.55),
    )
    // [/]
}

fn voice_aura_colors(theme: &Theme) -> impl IntoElement {
    // [voice-aura-colors]
    let spectrum = VoiceAuraColors::new(rgb(0x3987E5), rgb(0x9085E9), rgb(0xE87BA4));
    div()
        .relative()
        .overflow_hidden()
        .h(px(240.0))
        .child(
            VoiceAura::new("aura-spectrum", theme)
                .state(VoiceAuraState::Speaking)
                .level(0.8)
                .colors(spectrum),
        )
    // [/]
}

fn voice_aura_show(theme: &Theme, visible: bool) -> impl IntoElement {
    // [voice-aura-show]
    // `visible(false)` sinks it over 0.55 s; `visible(true)` (or `show()`) rises it over 0.9 s.
    VoiceAura::new("aura-visible", theme)
        .state(VoiceAuraState::Thinking)
        .visible(visible)
    // [/]
}
