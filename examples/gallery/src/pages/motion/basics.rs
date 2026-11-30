//! Núcleo (lote 1a): Tween, SpringValue, stagger and the state layer.

use gpui::AnyElement;

use super::pending;
use crate::app::Gallery;
use crate::pages::P;

/// The examples of this group. Replace each `pending` with the live demo when the primitive lands.
pub fn blocks(_g: &mut Gallery, p: &P) -> Vec<AnyElement> {
    vec![
        pending(
            p,
            "Tween<T>",
            "1a",
            "Interpolación con curva y duración, interrumpible sin saltos (retarget).",
            "Interpolation with a curve and a duration, interruptible without jumps (retarget).",
        ),
        pending(
            p,
            "SpringValue",
            "1a",
            "Valor con resorte físico: converge y se detiene, sin frames en reposo.",
            "A value driven by a physical spring: it converges and stops, no frames at rest.",
        ),
        pending(
            p,
            "stagger()",
            "1a",
            "Retardos escalonados para entradas en cascada.",
            "Staggered delays for cascading entrances.",
        ),
        pending(
            p,
            "state_layer()",
            "1a",
            "Capa de estado (hover, press, foco) y DISABLED_OPACITY.",
            "State layer (hover, press, focus) and DISABLED_OPACITY.",
        ),
    ]
}
