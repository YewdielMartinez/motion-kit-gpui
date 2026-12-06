//! date-range-picker page: the web demo (`demos/date-range-picker`) plus presets and limits.

use gpui::{AnyElement, Context, Entity, Window, div, prelude::*, px};
use mk_ui::dates::{Date, month_name, today_utc};
use mk_ui::{DateRange, DateRangePicker, DateRangePickerEvent, DateRangePreset};

use crate::app::Gallery;
use crate::pages::P;

#[derive(Default)]
pub struct DateRangePickerDemo {
    report: Option<Entity<DateRangePicker>>,
    presets: Option<Entity<DateRangePicker>>,
    limited: Option<Entity<DateRangePicker>>,
    disabled: Option<Entity<DateRangePicker>>,
}

fn day_text(day: Date, es: bool) -> String {
    let locale = if es { "es" } else { "en" };
    let name = month_name(day.month(), locale).unwrap_or("");
    if es {
        format!("{} de {}", day.day(), name)
    } else {
        format!("{} {}", name, day.day())
    }
}

fn range_text(range: Option<DateRange>, es: bool) -> String {
    match range {
        Some(r) if es => format!(
            "Del {} al {}",
            day_text(r.start, true),
            day_text(r.end, true)
        ),
        Some(r) => format!(
            "From {} to {}",
            day_text(r.start, false),
            day_text(r.end, false)
        ),
        None if es => "Sin periodo".into(),
        None => "No period".into(),
    }
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = p.t;
    let today = today_utc();
    let es = p.tr("es", "en") == "es";
    let locale = if es { "es" } else { "en-US" };
    let state = g.state::<DateRangePickerDemo>();
    let mut make =
        |slot: &mut Option<Entity<DateRangePicker>>,
         build: &dyn Fn(&mut Context<DateRangePicker>) -> DateRangePicker| {
            slot.get_or_insert_with(|| {
                let picker = cx.new(build);
                cx.subscribe(&picker, |_, _, _: &DateRangePickerEvent, cx| cx.notify())
                    .detach();
                picker
            })
            .clone()
        };
    let report = make(&mut state.report, &|cx| {
        DateRangePicker::new("drp-report", t, cx).locale(locale)
    });
    let presets = make(&mut state.presets, &|cx| {
        DateRangePicker::new("drp-presets", t, cx)
            .locale(locale)
            .presets(vec![
                DateRangePreset::new(p.tr("Esta semana", "This week"), today, today.add_days(6)),
                DateRangePreset::new(
                    p.tr("Próximos 14 días", "Next 14 days"),
                    today,
                    today.add_days(13),
                ),
                DateRangePreset::new(
                    p.tr("Próximo mes", "Next month"),
                    today.add_days(1),
                    today.add_days(30),
                ),
            ])
    });
    let limited = make(&mut state.limited, &|cx| {
        DateRangePicker::new("drp-limited", t, cx)
            .locale(locale)
            .min(Some(today))
            .unavailable([today.add_days(4), today.add_days(5), today.add_days(9)])
    });
    let disabled = make(&mut state.disabled, &|cx| {
        DateRangePicker::new("drp-off", t, cx)
            .locale(locale)
            .disabled(true)
            .value(Some(DateRange {
                start: today,
                end: today.add_days(3),
            }))
    });
    for e in [&report, &presets, &limited, &disabled] {
        e.update(cx, |picker, cx| picker.set_theme(t, cx));
    }

    let c = t.colors;
    let shown = range_text(report.read(cx).value_range(), es);
    let live = div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div()
                .text_size(px(15.0))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(c.text)
                .child(p.tr("Periodo del informe", "Report period")),
        )
        .child(report)
        .child(div().text_size(px(14.0)).text_color(c.text).child(shown))
        .child(p.caption(p.tr(
            "Escribe un fin anterior al inicio para ver el error.",
            "Type an end before the start to see the error.",
        )));

    let variants = p
        .row(28.0)
        .child(p.cell(p.tr("Con atajos", "With presets"), presets))
        .child(p.cell(
            p.tr(
                "Desde hoy · 4, 5 y 9 días no disponibles",
                "From today · days 4, 5 and 9 unavailable",
            ),
            limited,
        ))
        .child(p.cell(p.tr("Deshabilitado · 0.38", "Disabled · 0.38"), disabled));

    p.section_page(
        p.tr(
            "Dos fechas por segmentos y un botón de calendario. El botón abre un calendario de rangos (dos meses desde 680 px) que crece desde él y cuyo contenido entra en cascada. Elegir rellena los campos, el panel se queda mientras se dibuja la banda y se pliega; escribir valida (un fin anterior al inicio sacude el campo al salir). Esc cierra y devuelve el foco. La semana empieza en lunes.",
            "Two segmented dates and a calendar button. The button opens a range calendar (two months from 680 px) that grows out of it with its content flowing in. Picking fills the fields, the panel stays while the band draws and then folds back; typing validates (an end before the start shakes the field when focus leaves). Esc closes and returns focus. The week starts on Monday.",
        ),
        vec![
            p.example(
                p.tr("Selector de rango", "Range picker"),
                Some(p.tr(
                    "Tab recorre día, mes, año; flechas cambian el segmento; los dígitos avanzan solos.",
                    "Tab walks day, month, year; arrows step the segment; digits advance on their own.",
                )),
                live,
                Some("date-range-picker"),
            ),
            p.example(
                p.tr("Atajos, límites y estados", "Presets, limits and states"),
                None,
                variants,
                Some("date-range-picker-presets"),
            ),
        ],
    )
}
