//! Snippets of the `date_range_picker` page (compile-checked; see `snippets/mod.rs`).

use gpui::{AppContext as _, Context, Entity};
use mk_theme::Theme;
use mk_ui::dates::Date;
use mk_ui::{DateRangePicker, DateRangePickerEvent, DateRangePreset};

use super::Settings;

fn date_range_picker(theme: Theme, cx: &mut Context<Settings>) -> Entity<DateRangePicker> {
    // [date-range-picker]
    let picker = cx.new(|cx| DateRangePicker::new("periodo", theme, cx).locale("es"));
    cx.subscribe(&picker, |_this, _picker, event: &DateRangePickerEvent, _cx| {
        // Only valid ranges arrive (an end before the start never does).
        let DateRangePickerEvent::Changed(_range) = event;
    })
    .detach();
    // [/]
    picker
}

fn date_range_picker_presets(
    theme: Theme,
    today: Date,
    cx: &mut Context<Settings>,
) -> Entity<DateRangePicker> {
    // [date-range-picker-presets]
    cx.new(|cx| {
        DateRangePicker::new("viaje", theme, cx)
            .min(Some(today))
            .unavailable([today.add_days(4)])
            .presets(vec![DateRangePreset::new(
                "Próximos 14 días",
                today,
                today.add_days(13),
            )])
    })
    // [/]
}
