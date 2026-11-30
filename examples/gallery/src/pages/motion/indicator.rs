//! Indicador y morph (lote 1d): SlideIndicator and morph_rect.

use gpui::AnyElement;

use super::pending;
use crate::app::Gallery;
use crate::pages::P;

/// The examples of this group. Replace each `pending` with the live demo when the primitive lands.
pub fn blocks(_g: &mut Gallery, p: &P) -> Vec<AnyElement> {
    vec![
        pending(
            p,
            "SlideIndicator",
            "1d",
            "Indicador que se desliza entre elementos medidos (SWATCH 450 ms o DOCK_PILL).",
            "Indicator that slides between measured elements (SWATCH 450 ms or DOCK_PILL).",
        ),
        pending(
            p,
            "morph_rect",
            "1d",
            "Un rectángulo que se transforma en otro (origen físico de popovers y diálogos).",
            "One rectangle that transforms into another (physical origin of popovers and dialogs).",
        ),
    ]
}
