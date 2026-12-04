//! calendar page: the event calendar and the range calendar.

use gpui::{AnyElement, Context, Entity, Window, div, prelude::*, px};
use mk_ui::dates::today_utc;
use mk_ui::{Calendar, CalendarEntry, CalendarEntryStatus, RangeCalendar, RangeSelection};

use crate::app::Gallery;
use crate::pages::P;

/// The demo entities live in the page state; they are created on first render.
#[derive(Default)]
pub struct CalendarDemoState {
    month: Option<Entity<Calendar>>,
    range: Option<Entity<RangeCalendar>>,
    single: Option<Entity<RangeCalendar>>,
    blocked: Option<Entity<RangeCalendar>>,
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = p.t;
    let today = today_utc();
    let state = g.state::<CalendarDemoState>();

    let month = state
        .month
        .get_or_insert_with(|| {
            cx.new(|cx| {
                Calendar::new("calendar-demo", t, cx).events([
                    CalendarEntry::new("review", "Revisión", today.add_days(1)).time("10:00"),
                    CalendarEntry::new("launch", "Lanzamiento", today.add_days(3))
                        .end(today.add_days(5))
                        .all_day(true),
                    CalendarEntry::new("sync", "Sync", today.add_days(3)).time("16:30"),
                    CalendarEntry::new("done", "Informe", today.add_days(-2))
                        .status(CalendarEntryStatus::Done)
                        .time("09:00"),
                    CalendarEntry::new("cancel", "Demo", today.add_days(6))
                        .status(CalendarEntryStatus::Cancelled)
                        .time("12:00"),
                ])
            })
        })
        .clone();
    let range = state
        .range
        .get_or_insert_with(|| {
            cx.new(|cx| RangeCalendar::new("range-demo", t, cx).visible_months(2))
        })
        .clone();
    let single = state
        .single
        .get_or_insert_with(|| {
            cx.new(|cx| RangeCalendar::new("range-single", t, cx).selection(RangeSelection::Single))
        })
        .clone();
    let blocked = state
        .blocked
        .get_or_insert_with(|| {
            cx.new(|cx| {
                RangeCalendar::new("range-blocked", t, cx)
                    .min(Some(today))
                    .unavailable([today.add_days(4), today.add_days(5), today.add_days(9)])
            })
        })
        .clone();
    month.update(cx, |c, cx| c.set_theme(t, cx));
    for e in [&range, &single, &blocked] {
        e.update(cx, |c, cx| c.set_theme(t, cx));
    }

    let row = |a: Entity<RangeCalendar>, b: Entity<RangeCalendar>| {
        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_start()
            .gap(px(32.0))
            .child(a)
            .child(b)
    };

    p.section_page(
        p.tr(
            "Calendario de eventos (mes / semana) y selector de rangos. Entidades que guardan mes, foco y animación; emiten eventos al elegir. Flechas, Re Pág / Av Pág, Inicio / Fin y Enter.",
            "Event calendar (month / week) and range picker. Entities that keep month, focus and animation; they emit events on pick. Arrows, PageUp / PageDown, Home / End and Enter.",
        ),
        vec![
            p.example(
                p.tr("Calendario con eventos", "Calendar with events"),
                Some(p.tr(
                    "El mes se desliza (sale -30 px en 0,12 s, entra en 0,25 s tras 0,1 s). Eventos de varios días repetidos en cada día.",
                    "The month slides (out -30 px in 0.12 s, in 0.25 s after 0.1 s). Multi-day events repeat on every day.",
                )),
                div().w_full().child(month),
                Some("calendar"),
            ),
            p.example(
                p.tr("Rango de fechas", "Date range"),
                Some(p.tr(
                    "Dos clics: la banda se dibuja día a día (0,22 s, 12 ms entre días) y el último día rebota.",
                    "Two clicks: the band draws day by day (0.22 s, 12 ms apart) and the last day pops.",
                )),
                range,
                Some("range-calendar"),
            ),
            p.example(
                p.tr("Un día y días no disponibles", "Single day and unavailable days"),
                Some(p.tr(
                    "Un clic elige un día. Un día no válido hace shake.",
                    "One click picks a day. An invalid day shakes.",
                )),
                row(single, blocked),
                None,
            ),
        ],
    )
}
