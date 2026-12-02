//! status page.

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::{Button, RowStatus, Spinner, StatusDot, StatusGlyph, StatusPill, StatusTone};

use super::noop;
use crate::app::Gallery;
use crate::pages::P;

pub fn render(
    _g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let glyphs = p.row(32.0).children(
        [
            (RowStatus::Working, p.tr("Trabajando", "Working")),
            (RowStatus::Waiting, p.tr("Esperando", "Waiting")),
            (RowStatus::Done, p.tr("Hecho", "Done")),
            (RowStatus::Error, "Error"),
        ]
        .into_iter()
        .map(|(s, label)| {
            p.cell(
                label,
                div()
                    .size(px(36.0))
                    .rounded(px(10.0))
                    .bg(t.colors.surface_2)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(StatusGlyph::new(t, s)),
            )
        }),
    );
    let spin = p
        .row(32.0)
        .child(p.cell("accent", Spinner::new(t.colors.accent)))
        .child(p.cell("muted", Spinner::new(t.colors.muted)))
        .child(
            p.cell(
                p.tr("Junto a un botón", "Next to a button"),
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        Button::tonal("st-btn", t, p.tr("Publicando…", "Publishing…"))
                            .disabled(true),
                    )
                    .child(Spinner::new(t.colors.accent)),
            ),
        );

    let dot_box = |dot: StatusDot| {
        div()
            .size(px(36.0))
            .rounded(px(10.0))
            .bg(t.colors.surface_2)
            .flex()
            .items_center()
            .justify_center()
            .child(dot)
    };
    let dots = p
        .row(32.0)
        .child(p.cell(
            p.tr("En línea (pulso)", "Online (pulse)"),
            dot_box(StatusDot::new(t, StatusTone::Online)),
        ))
        .child(p.cell(
            p.tr("Ocupado", "Busy"),
            dot_box(StatusDot::new(t, StatusTone::Busy)),
        ))
        .child(p.cell(
            p.tr("Desconectado", "Offline"),
            dot_box(StatusDot::new(t, StatusTone::Offline)),
        ))
        .child(p.cell("Error", dot_box(StatusDot::new(t, StatusTone::Error))))
        .child(p.cell(
            p.tr("Sin pulso", "No pulse"),
            dot_box(StatusDot::new(t, StatusTone::Online).pulse(false)),
        ));

    let pills = p
        .row(24.0)
        .child(p.cell(
            p.tr("Reposo", "Rest"),
            StatusPill::new(
                "status-pill-rest",
                t,
                StatusTone::Online,
                p.tr("Disponible", "Available"),
            ),
        ))
        .child(
            p.cell(
                p.tr("Con detalle", "With detail"),
                StatusPill::new(
                    "status-pill-detail",
                    t,
                    StatusTone::Online,
                    p.tr("En línea", "Online"),
                )
                .detail("v0.20 · us-east")
                .on_click(noop),
            ),
        )
        .child(
            p.cell(
                p.tr("Con flecha", "With arrow"),
                StatusPill::new(
                    "status-pill-arrow",
                    t,
                    StatusTone::Busy,
                    p.tr("Compilando", "Building"),
                )
                .detail("3/4")
                .trailing_arrow(true)
                .on_click(noop),
            ),
        )
        .child(
            p.cell(
                "Error",
                StatusPill::new(
                    "status-pill-error",
                    t,
                    StatusTone::Error,
                    p.tr("Sin respuesta", "Unreachable"),
                )
                .detail("503")
                .on_click(noop),
            ),
        )
        .child(
            p.cell(
                p.tr("Foco de teclado", "Keyboard focus"),
                StatusPill::new(
                    "status-pill-focus",
                    t,
                    StatusTone::Online,
                    p.tr("Foco", "Focus"),
                )
                .detail("Enter")
                .trailing_arrow(true)
                .on_click(noop),
            ),
        )
        .child(
            p.cell(
                p.tr("Deshabilitado", "Disabled"),
                StatusPill::new(
                    "status-pill-disabled",
                    t,
                    StatusTone::Offline,
                    p.tr("Desconectado", "Offline"),
                )
                .detail(p.tr("Inactivo", "Idle"))
                .disabled(true)
                .on_click(noop),
            ),
        );

    p.section_page(
        p.tr(
            "La marca de 16 px del ciclo de vida de una fila, el spinner de barras, el punto vivo StatusDot y la cápsula StatusPill. Solo StatusGlyph::Working, Spinner y StatusDot::Online con pulso animan mientras están en pantalla (con reducir movimiento se quedan quietos).",
            "The 16 px lifecycle mark of a row, the bar spinner, the live StatusDot and the StatusPill capsule. Only StatusGlyph::Working, Spinner and pulsing Online StatusDot animate while on screen (reduce motion freezes them).",
        ),
        vec![
            p.example("StatusGlyph", None, glyphs, Some("status")),
            p.example("Spinner", None, spin, None),
            p.example(
                "StatusDot",
                Some(p.tr(
                    "Punto de 8 px con halo radial en ciclo de 1.6 s (escala 1 -> 2.6, opacidad 0.6 -> 0). Solo Online pulsa por defecto.",
                    "8 px dot with a 1.6 s radial halo cycle (scale 1 -> 2.6, opacity 0.6 -> 0). Only Online pulses by default.",
                )),
                dots,
                None,
            ),
            p.example(
                "StatusPill",
                Some(p.tr(
                    "Paridad de escritorio: altura de 28 px frente a los 40 px de la web (.mk-status), relleno surface_2, borde outline_soft de 1 px, elevación -1 px y flecha +2 px en hover.",
                    "Desktop parity: 28 px height vs 40 px on web (.mk-status), surface_2 fill, 1 px outline_soft border, -1 px hover lift and +2 px arrow slide.",
                )),
                pills,
                Some("status-pill"),
            ),
        ],
    )
}
