//! copy_button and animated_check page.

use std::time::Instant;

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::animated_check::AnimatedCheck;
use mk_ui::copy_button::{CopyButton, CopyFeedback};
use mk_ui::{Button, ButtonSize};

use crate::app::Gallery;
use crate::pages::P;

#[derive(Default)]
pub struct CopyPageState {
    check_at: Option<Instant>,
    icon_only: CopyFeedback,
    with_label: CopyFeedback,
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let c = t.colors;
    let sample = "cargo test -p mk_ui";

    let (check_at, icon_copied_at, label_copied_at) = {
        let st = g.state::<CopyPageState>();
        (st.check_at, st.icon_only.copied_at, st.with_label.copied_at)
    };

    let this_check = p.this.clone();
    let replay_check = Button::tonal("cp-replay", t, p.tr("Reproducir", "Replay"))
        .size(ButtonSize::Sm)
        .on_click(move |_, _, cx| {
            this_check.update(cx, |g, cx| {
                g.state::<CopyPageState>().check_at = Some(mk_ui::motion::now());
                cx.notify();
            });
        });

    let check_demo = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(12.0))
        .child(
            div()
                .size(px(32.0))
                .rounded_full()
                .bg(c.surface_2)
                .border_1()
                .border_color(c.outline_soft)
                .flex()
                .items_center()
                .justify_center()
                .child(
                    AnimatedCheck::new(c.success.into())
                        .size(px(16.0))
                        .stroke_width(px(2.0))
                        .animate_from(check_at),
                ),
        )
        .child(replay_check);

    let this_icon = p.this.clone();
    let live_icon = CopyButton::new("cp-live-icon", t, sample)
        .copied_at(icon_copied_at)
        .tooltip(p.tr("Copiar comando", "Copy command"))
        .on_copy(move |_, cx| {
            this_icon.update(cx, |g, cx| {
                g.state::<CopyPageState>().icon_only.schedule_revert(cx);
            });
        });

    let this_label = p.this.clone();
    let live_label = CopyButton::new("cp-live-label", t, sample)
        .label(p.tr("Copiar", "Copy"))
        .copied_label(p.tr("Copiado", "Copied"))
        .copied_at(label_copied_at)
        .on_copy(move |_, cx| {
            this_label.update(cx, |g, cx| {
                g.state::<CopyPageState>().with_label.schedule_revert(cx);
            });
        });

    let interactive = p
        .row(24.0)
        .child(p.cell("AnimatedCheck", check_demo))
        .child(p.cell(p.tr("Solo icono (2 s)", "Icon only (2 s)"), live_icon))
        .child(p.cell(p.tr("Con etiqueta (2 s)", "With label (2 s)"), live_label));

    let states = p
        .row(24.0)
        .child(p.cell(
            p.tr("Reposo", "Rest"),
            CopyButton::new("cp-rest", t, sample),
        ))
        .child(p.cell(
            p.tr("Copiado", "Copied"),
            CopyButton::new("cp-done", t, sample).copied(true),
        ))
        .child(p.cell(
            p.tr("Foco de teclado", "Keyboard focus"),
            CopyButton::new("cp-focus", t, sample),
        ))
        .child(p.cell(
            p.tr("Deshabilitado", "Disabled"),
            CopyButton::new("cp-off", t, sample).disabled(true),
        ));

    let sizes = p
        .row(24.0)
        .child(p.cell(
            "Sm · 28 px",
            CopyButton::new("cp-sm", t, sample).size(ButtonSize::Sm),
        ))
        .child(p.cell(
            "Md · 32 px",
            CopyButton::new("cp-md", t, sample).size(ButtonSize::Md),
        ))
        .child(p.cell(
            "Lg · 40 px",
            CopyButton::new("cp-lg", t, sample).size(ButtonSize::Lg),
        ));

    let labeled = p
        .row(24.0)
        .child(p.cell(
            p.tr("Reposo", "Rest"),
            CopyButton::new("cp-lbl-rest", t, sample).label(p.tr("Copiar", "Copy")),
        ))
        .child(
            p.cell(
                p.tr("Copiado", "Copied"),
                CopyButton::new("cp-lbl-done", t, sample)
                    .label(p.tr("Copiar", "Copy"))
                    .copied_label(p.tr("Copiado", "Copied"))
                    .copied(true),
            ),
        )
        .child(
            p.cell(
                p.tr("Deshabilitado", "Disabled"),
                CopyButton::new("cp-lbl-off", t, sample)
                    .label(p.tr("Copiar", "Copy"))
                    .disabled(true),
            ),
        );

    let parity = p.caption(p.tr(
        "Paridad web (botón de copia del code-block): en reposo texto al 8 % (14 % al pasar); al copiar se invierte a texto / fondo, la marca entra con escala .4 → 1 (400 ms POP) y el ancho salta con resorte PLAYFUL de 450 ms; copia en clic, Enter o Espacio y revierte a los 2000 ms con un único timer (0 frames en reposo y bajo movimiento reducido).",
        "Web parity (the code-block copy button): text at 8 % at rest (14 % on hover); copying inverts it to text / bg, the check pops in from .4 (400 ms POP) and the width springs with a 450 ms PLAYFUL curve; it copies on click, Enter or Space and reverts after 2000 ms via a single one-shot timer (0 frames at rest and under reduced motion).",
    ));

    p.section_page(
        p.tr(
            "Botón de copia al portapapeles con confirmación (marca que entra con escala, colores invertidos) y reversión automática tras 2 s sin frames en reposo.",
            "Copy-to-clipboard button with a popping check and inverted colours as confirmation, and an automatic 2 s revert with zero idle frames.",
        ),
        vec![
            p.example(
                p.tr("Demo interactiva", "Interactive demo"),
                Some(p.tr(
                    "Pulsa Reproducir para ver el trazo de AnimatedCheck o haz clic en los botones de copia.",
                    "Press Replay to watch the AnimatedCheck stroke or click the copy buttons.",
                )),
                interactive,
                Some("copy-button"),
            ),
            p.example(
                p.tr("Estados", "States"),
                Some(p.tr(
                    "Superficie surface_2 con borde 1 px outline_soft en reposo; tinte de éxito en copiado; anillo de foco solo para teclado.",
                    "surface_2 fill with 1 px outline_soft border at rest; soft success tint when copied; keyboard-only focus ring.",
                )),
                states,
                None,
            ),
            p.example(p.tr("Tamaños", "Sizes"), None, sizes, None),
            p.example(
                p.tr("Con etiqueta", "With label"),
                None,
                labeled,
                None,
            ),
            p.example(
                p.tr("Nota de paridad", "Parity note"),
                None,
                parity,
                None,
            ),
        ],
    )
}
