//! Snippets of the `time_field` page (compile-checked; see `snippets/mod.rs`).

use gpui::{Entity, IntoElement};
use mk_theme::Theme;
use mk_ui::segment_field::parse_time;
use mk_ui::{SegmentFieldModel, SegmentKind, TimeField, TimeFieldState};

use super::Settings;

fn time_field(theme: &Theme, this: Entity<Settings>) -> impl IntoElement {
    // [time-field]
    let state = TimeFieldState::shared(SegmentFieldModel::new(
        SegmentKind::Time,
        "es",
        None, // the locale's cycle: es = 24 h, en-US = 12 h
        false,
    ));
    // Keep `state` in your view and clone it into the element on every render.
    TimeField::new("hora", theme, state)
        .minute_step(5)
        .on_change(move |value, _, cx| {
            this.update(cx, |_settings, cx| {
                let _ = &value; // Some("09:30"), or None while incomplete
                cx.notify();
            });
        })
    // [/]
}

fn time_field_range(theme: &Theme) -> impl IntoElement {
    // [time-field-range]
    let state = TimeFieldState::shared(SegmentFieldModel::new(
        SegmentKind::Time,
        "en-US",
        Some(true),
        false,
    ));
    TimeField::new("horario", theme, state)
        .min(parse_time("09:00"))
        .max(parse_time("17:00"))
    // [/]
}
