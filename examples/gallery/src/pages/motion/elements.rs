//! Elementos (lote 1b): press, shake, ring, enter / exit and collapse.

use gpui::AnyElement;

use super::pending;
use crate::app::Gallery;
use crate::pages::P;

/// The examples of this group. Replace each `pending` with the live demo when the primitive lands.
pub fn blocks(_g: &mut Gallery, p: &P) -> Vec<AnyElement> {
    vec![
        pending(
            p,
            "press_squash",
            "1b",
            "Aplastado al pulsar con el rebote CLICK.",
            "Squash on press with the CLICK bounce.",
        ),
        pending(
            p,
            "shake",
            "1b",
            "Sacudida de error para campos inválidos.",
            "Error shake for invalid fields.",
        ),
        pending(
            p,
            "ring_pulse",
            "1b",
            "Pulso del anillo de foco o de éxito.",
            "Pulse of the focus or success ring.",
        ),
        pending(
            p,
            "enter / exit",
            "1b",
            "Entradas Rise, Pop y Soft con escalonado; salidas Up, Left y Down.",
            "Rise, Pop and Soft entrances with stagger; Up, Left and Down exits.",
        ),
        pending(
            p,
            "collapse",
            "1b",
            "Plegado de altura para acordeones y paneles.",
            "Height collapse for accordions and panels.",
        ),
    ]
}
