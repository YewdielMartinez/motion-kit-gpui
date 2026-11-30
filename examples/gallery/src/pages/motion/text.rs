//! Cifras y texto (lote 1c): RollingText and TweenNumber.

use gpui::AnyElement;

use super::pending;
use crate::app::Gallery;
use crate::pages::P;

/// The examples of this group. Replace each `pending` with the live demo when the primitive lands.
pub fn blocks(_g: &mut Gallery, p: &P) -> Vec<AnyElement> {
    vec![
        pending(
            p,
            "RollingText",
            "1c",
            "Texto que rueda: solo giran los dígitos que cambian.",
            "Rolling text: only the digits that change turn.",
        ),
        pending(
            p,
            "TweenNumber",
            "1c",
            "Cifra que cuenta hasta su valor (countTo).",
            "A number that counts up to its value (countTo).",
        ),
    ]
}
