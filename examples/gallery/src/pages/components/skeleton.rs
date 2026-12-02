//! skeleton page.

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::skeleton::{Skeleton, SkeletonAnimation};

use crate::app::Gallery;
use crate::pages::P;

pub fn render(
    _g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let c = t.colors;

    let primitives = p
        .row(28.0)
        .child(p.cell(
            p.tr(
                "Texto (3 líneas · última 65 %)",
                "Text (3 lines · last 65 %)",
            ),
            div().w(px(240.0)).max_w_full().child(Skeleton::text(t, 3)),
        ))
        .child(p.cell(
            p.tr("Bloque (180 × 72 px)", "Block (180 × 72 px)"),
            Skeleton::block(t, Some(px(180.0)), px(72.0)),
        ))
        .child(
            p.cell(
                p.tr("Avatares (32 / 48 px)", "Avatars (32 / 48 px)"),
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(12.0))
                    .child(Skeleton::circle(t, px(32.0)))
                    .child(Skeleton::circle(t, px(48.0))),
            ),
        );

    let composite = div()
        .w_full()
        .max_w(px(360.0))
        .p(px(16.0))
        .rounded(px(16.0))
        .bg(c.bg)
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(Skeleton::block(t, None, px(112.0)).radius(px(12.0)))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(12.0))
                .child(Skeleton::circle(t, px(40.0)))
                .child(div().flex_1().min_w_0().child(Skeleton::text(t, 2))),
        )
        .child(
            Skeleton::text(t, 3)
                .line_height(px(12.0))
                .gap(px(7.0))
                .radius(px(5.0)),
        );

    let anim_card = |label: &'static str, anim: SkeletonAnimation| {
        p.cell(
            label,
            div()
                .w(px(200.0))
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(10.0))
                        .child(Skeleton::circle(t, px(32.0)).animation(anim))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(Skeleton::text(t, 2).animation(anim)),
                        ),
                )
                .child(Skeleton::block(t, None, px(48.0)).animation(anim)),
        )
    };

    let comparison = p
        .row(24.0)
        .child(anim_card(
            p.tr("Shimmer (banda 1400 ms)", "Shimmer (1400 ms sheen)"),
            SkeletonAnimation::Shimmer,
        ))
        .child(anim_card(
            p.tr("Pulse (opacidad suave)", "Pulse (soft opacity)"),
            SkeletonAnimation::Pulse,
        ))
        .child(anim_card(
            p.tr("None (0 frames en reposo)", "None (0 frames at rest)"),
            SkeletonAnimation::None,
        ));

    let parity = div()
        .p(px(12.0))
        .rounded(px(10.0))
        .bg(c.surface_2)
        .text_size(px(12.5))
        .line_height(px(19.0))
        .text_color(c.muted)
        .child(p.tr(
            "Nota de paridad (web mk-skeleton): en web, el contenedor oculta [data-mk-skeleton-content] y lo revela con blurIn al terminar la carga. En GPUI, Skeleton es un placeholder declarativo sin estado sobre surface_2 (Text, Block, Circle) que la vista intercambia por el contenido real (combinable con motion::enter); con SkeletonAnimation::None o movimiento reducido solicita 0 frames.",
            "Parity note (web mk-skeleton): on the web, the container hides [data-mk-skeleton-content] and reveals it with blurIn when loading completes. In GPUI, Skeleton is a declarative stateless placeholder over surface_2 (Text, Block, Circle) that the view swaps for real content (combinable with motion::enter); SkeletonAnimation::None and reduced motion request 0 frames.",
        ));

    p.section_page(
        p.tr(
            "Marcadores de posición estructurales mientras cargan los datos: líneas de texto (última al 65 %), bloques y avatares circulares sobre surface_2.",
            "Structural loading placeholders while data arrives: text lines (final line at 65 %), rectangular blocks, and circular avatars over surface_2.",
        ),
        vec![
            p.example(
                p.tr("Primitivas", "Primitives"),
                Some(p.tr(
                    "Líneas de 14 px con gap de 8 px y radio de 6 px por defecto; bloque rectangular con ancho fijo o w_full() y círculos.",
                    "Default 14 px lines with 8 px gap and 6 px radius; rectangular block with fixed width or w_full() and circles.",
                )),
                primitives,
                Some("skeleton"),
            ),
            p.example(
                p.tr("Tarjeta compuesta", "Composite card"),
                Some(p.tr(
                    "Composición típica de portada, avatar con titular y extracto de texto.",
                    "Typical composition of media header, avatar with title, and body excerpt.",
                )),
                composite,
                None,
            ),
            p.example(
                p.tr("Comparativa de animación", "Animation comparison"),
                Some(p.tr(
                    "Shimmer desliza una banda luminosa sobre surface_2; Pulse modula la opacidad; None y movimiento reducido quedan estáticos sin pedir frames.",
                    "Shimmer sweeps a luminous sheen across surface_2; Pulse modulates opacity; None and reduced motion stay still with zero frame requests.",
                )),
                comparison,
                None,
            ),
            p.example(
                p.tr("Paridad con motion-kit web", "Web motion-kit parity"),
                None,
                parity,
                None,
            ),
        ],
    )
}
