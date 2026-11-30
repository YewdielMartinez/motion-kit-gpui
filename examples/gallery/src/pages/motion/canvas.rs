//! Canvas (lote 1e): Burst, DrawPath and Confetti.

use gpui::AnyElement;

use super::pending;
use crate::app::Gallery;
use crate::pages::P;

/// The examples of this group. Replace each `pending` with the live demo when the primitive lands.
pub fn blocks(_g: &mut Gallery, p: &P) -> Vec<AnyElement> {
    vec![
        pending(
            p,
            "Burst",
            "1e",
            "Ráfaga de partículas desde un punto.",
            "A particle burst from a point.",
        ),
        pending(
            p,
            "DrawPath",
            "1e",
            "Progreso de dibujo sobre un path (check, líneas, ramas).",
            "Draw progress along a path (check, lines, branches).",
        ),
        pending(
            p,
            "Confetti",
            "1e",
            "Confeti de celebración.",
            "Celebration confetti.",
        ),
    ]
}
