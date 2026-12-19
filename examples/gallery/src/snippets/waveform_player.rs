//! Snippets of the `waveform-player` page (compile-checked; see `snippets/mod.rs`).

use gpui::IntoElement;
use mk_theme::Theme;
use mk_ui::WaveformPlayer;

fn waveform_player(theme: &Theme, position: f32, playing: bool) -> impl IntoElement {
    // [waveform-player]
    WaveformPlayer::new("voice", theme)
        .peaks([0.2, 0.5, 0.9, 0.4]) // 0…1, hasta 256 barras
        .position(position)
        .duration(6.0)
        .playing(playing)
        .rate(1.0) // [1, 1.5, 2] por defecto
        .on_toggle(|_, _| { /* la app reproduce o pausa */ })
        .on_seek(|_secs, _, _| { /* la app busca a `secs` */ })
        .on_rate(|_rate, _, _| { /* la app cambia la velocidad */ })
    // [/]
}
