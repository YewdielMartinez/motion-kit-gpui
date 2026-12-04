//! time_field page.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::segment_field::parse_time;
use mk_ui::{SegmentFieldModel, SegmentKind, TimeField, TimeFieldState};

use crate::app::Gallery;
use crate::pages::P;

pub struct TimeFieldPageState {
    es: Rc<RefCell<TimeFieldState>>,
    en: Rc<RefCell<TimeFieldState>>,
    range: Rc<RefCell<TimeFieldState>>,
    seconds: Rc<RefCell<TimeFieldState>>,
    disabled: Rc<RefCell<TimeFieldState>>,
    value: Option<String>,
}

fn state(
    locale: &str,
    hour12: Option<bool>,
    seconds: bool,
    text: &str,
) -> Rc<RefCell<TimeFieldState>> {
    let shared = TimeFieldState::shared(SegmentFieldModel::new(
        SegmentKind::Time,
        locale,
        hour12,
        seconds,
    ));
    shared.borrow_mut().set_text(text);
    shared
}

impl Default for TimeFieldPageState {
    fn default() -> Self {
        Self {
            es: state("es", None, false, "09:30"),
            en: state("en-US", None, false, "14:05"),
            range: state("es", None, false, "10:00"),
            seconds: state("es", None, true, "08:15:30"),
            disabled: state("es", None, false, "12:00"),
            value: Some("09:30".into()),
        }
    }
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let c = t.colors;
    let (es, en, range, seconds, disabled, value) = {
        let st = g.state::<TimeFieldPageState>();
        (
            st.es.clone(),
            st.en.clone(),
            st.range.clone(),
            st.seconds.clone(),
            st.disabled.clone(),
            st.value.clone(),
        )
    };
    let w = 240.0_f32.min(p.width - 48.0);
    let cell = |label: &'static str, field: TimeField| {
        div()
            .w(px(w))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(field)
            .child(p.caption(label))
    };

    let this = p.this.clone();
    let live = TimeField::new("tf-es", t, es)
        .minute_step(5)
        .on_change(move |next, _, cx| {
            this.update(cx, |g, cx| {
                g.state::<TimeFieldPageState>().value = next;
                cx.notify();
            });
        });
    let shown = value.unwrap_or_else(|| "—".into());

    let basics = p
        .row(24.0)
        .child(cell(
            p.tr(
                "es · 24 h · PgUp/PgDn salta 5 min",
                "es · 24 h · PgUp/PgDn jumps 5 min",
            ),
            live,
        ))
        .child(cell("en-US · 12 h · AM/PM", TimeField::new("tf-en", t, en)))
        .child(cell(
            p.tr("Con segundos", "With seconds"),
            TimeField::new("tf-sec", t, seconds),
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(p.caption(p.tr("Valor (24 h)", "Value (24 h)")))
                .child(div().text_size(px(14.0)).text_color(c.text).child(shown)),
        );

    let states = p
        .row(24.0)
        .child(cell(
            p.tr(
                "min 09:00 · max 17:00 · escribe 20:00 y sacude",
                "min 09:00 · max 17:00 · type 20:00 to shake",
            ),
            TimeField::new("tf-range", t, range)
                .min(parse_time("09:00"))
                .max(parse_time("17:00")),
        ))
        .child(cell(
            p.tr("Deshabilitado · 0.38", "Disabled · 0.38"),
            TimeField::new("tf-off", t, disabled).disabled(true),
        ));

    p.section_page(
        p.tr(
            "Campo de hora segmentado sobre SegmentField: cifras que ruedan (0.28 s), píldora de foco que se desliza (0.35 s), flechas, Re Pág/Av Pág, Inicio/Fin, escritura con avance automático y Retroceso. Fuera de rango, sacudida única de ±5 px.",
            "Segmented time field over SegmentField: rolling digits (0.28 s), a gliding focus pill (0.35 s), arrows, PageUp/PageDown, Home/End, typing with auto-advance and Backspace. Out of range, one ±5 px shake.",
        ),
        vec![
            p.example(p.tr("Formatos", "Formats"), None, basics, Some("time-field")),
            p.example(
                p.tr("Rango y estados", "Range & states"),
                None,
                states,
                Some("time-field-range"),
            ),
        ],
    )
}
