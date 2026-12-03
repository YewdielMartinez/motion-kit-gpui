//! Reflow (FLIP): `ReflowState`, `reflow_container`, `reflow_item` and `ReflowEnter`.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{AnyElement, FontWeight, SharedString, div, prelude::*, px};
use mk_ui::motion::{REFLOW_DURATION, ReflowState, now, reflow_container, reflow_item};
use mk_ui::{Button, Card, CardTone, Icon, SegmentedControl};

use super::{State, controls, on_change, on_click, well};
use crate::app::Gallery;
use crate::pages::P;

const MAX_CARDS: usize = 12;
const INITIAL_CARDS: usize = 6;

struct CardSpec {
    es: &'static str,
    en: &'static str,
    tag_es: &'static str,
    tag_en: &'static str,
    tone: usize,
}

const CATALOG: [CardSpec; 8] = [
    CardSpec {
        es: "Entrada",
        en: "Entrance",
        tag_es: "Curva",
        tag_en: "Ease",
        tone: 0,
    },
    CardSpec {
        es: "Resorte",
        en: "Spring",
        tag_es: "Física",
        tag_en: "Physics",
        tone: 1,
    },
    CardSpec {
        es: "Escalonado",
        en: "Stagger",
        tag_es: "Ritmo",
        tag_en: "Rhythm",
        tone: 2,
    },
    CardSpec {
        es: "Indicador",
        en: "Indicator",
        tag_es: "Origen",
        tag_en: "Origin",
        tone: 3,
    },
    CardSpec {
        es: "Morph",
        en: "Morph",
        tag_es: "Superficie",
        tag_en: "Surface",
        tone: 0,
    },
    CardSpec {
        es: "Trazo",
        en: "Stroke",
        tag_es: "Vector",
        tag_en: "Vector",
        tone: 1,
    },
    CardSpec {
        es: "Pulso",
        en: "Pulse",
        tag_es: "Anillo",
        tag_en: "Ring",
        tone: 2,
    },
    CardSpec {
        es: "Conteo",
        en: "Counter",
        tag_es: "Dígitos",
        tag_en: "Digits",
        tone: 3,
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CardEntry {
    id: u64,
    spec: usize,
}

pub struct Demo {
    state: Rc<RefCell<ReflowState>>,
    items: Vec<CardEntry>,
    next_id: u64,
    grid: bool,
    seed: u64,
}

impl Default for Demo {
    fn default() -> Self {
        let mut state = ReflowState::new();
        state.set_scale_size(true);
        let items = (1..=INITIAL_CARDS as u64)
            .map(|id| CardEntry {
                id,
                spec: ((id as usize) - 1) % CATALOG.len(),
            })
            .collect();
        Self {
            state: Rc::new(RefCell::new(state)),
            items,
            next_id: INITIAL_CARDS as u64 + 1,
            grid: false,
            seed: 0x9E37_79B9_7F4A_7C15,
        }
    }
}

impl Demo {
    fn rand(&mut self, below: usize) -> usize {
        self.seed ^= self.seed >> 12;
        self.seed ^= self.seed << 25;
        self.seed ^= self.seed >> 27;
        (self.seed.wrapping_mul(0x2545_F491_4F6C_DD1D) % (below.max(1) as u64)) as usize
    }

    fn shuffle(&mut self) {
        if self.items.len() < 2 {
            return;
        }
        let orig = self.items.clone();
        for _ in 0..8 {
            for i in (1..self.items.len()).rev() {
                let j = self.rand(i + 1);
                self.items.swap(i, j);
            }
            if self.items != orig {
                return;
            }
        }
        self.items.swap(0, 1);
    }

    fn reverse(&mut self) {
        self.items.reverse();
    }

    fn add_card(&mut self) {
        if self.items.len() >= MAX_CARDS {
            return;
        }
        let id = self.next_id;
        self.next_id += 1;
        let spec = ((id as usize) - 1) % CATALOG.len();
        self.items.insert(0, CardEntry { id, spec });
    }

    fn remove_card(&mut self) {
        if !self.items.is_empty() {
            self.items.remove(0);
        }
    }

    fn set_grid(&mut self, grid: bool) {
        self.grid = grid;
    }
}

fn trigger(p: &P, btn: Button, f: impl Fn(&mut Demo) + 'static) -> Button {
    btn.on_click(on_click(&p.this, move |s| {
        s.play();
        f(&mut s.reflow);
    }))
}

fn card_element(p: &P, entry: CardEntry, grid: bool) -> AnyElement {
    let t = p.t;
    let c = t.colors;
    let spec = &CATALOG[entry.spec];
    let dot_color = [c.accent, c.success, c.warning, c.info][spec.tone % 4];
    let badge = format!("#{:02}", entry.id);

    let dot = div()
        .size(px(8.0))
        .flex_none()
        .rounded(px(4.0))
        .bg(dot_color);
    let id_badge = div()
        .flex_none()
        .whitespace_nowrap()
        .font_family(t.typography.mono_family)
        .text_size(px(11.0))
        .text_color(c.muted)
        .child(badge);
    let title = div()
        .min_w_0()
        .whitespace_nowrap()
        .overflow_hidden()
        .text_size(px(13.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(c.text)
        .child(p.tr(spec.es, spec.en));
    let tag = div()
        .flex_none()
        .whitespace_nowrap()
        .px(px(8.0))
        .py(px(2.0))
        .rounded(px(6.0))
        .bg(c.surface_3)
        .text_size(px(11.0))
        .text_color(c.muted)
        .child(p.tr(spec.tag_es, spec.tag_en));

    let card = Card::new(&t).tone(CardTone::High, &t).radius(12.0);
    if grid {
        card.w(px(168.0))
            .h(px(80.0))
            .flex_none()
            .p(px(12.0))
            .flex()
            .flex_col()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(id_badge)
                    .child(dot),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(6.0))
                    .child(title)
                    .child(tag),
            )
            .into_any_element()
    } else {
        card.w_full()
            .max_w(px(540.0))
            .h(px(48.0))
            .px(px(14.0))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .child(
                div()
                    .min_w_0()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .child(dot)
                    .child(id_badge)
                    .child(title),
            )
            .child(tag)
            .into_any_element()
    }
}

fn reflow_block(g: &mut Gallery, p: &P) -> AnyElement {
    let t = p.t;
    let c = t.colors;
    let (state, items, grid) = {
        let d = &g.state::<State>().reflow;
        d.state.borrow_mut().begin_frame(now());
        (d.state.clone(), d.items.clone(), d.grid)
    };
    let count = items.len();

    let bar = controls(8.0)
        .child(trigger(
            p,
            Button::tonal("reflow-shuffle", &t, p.tr("Barajar", "Shuffle"))
                .icon(Icon::Sort)
                .disabled(count < 2),
            Demo::shuffle,
        ))
        .child(trigger(
            p,
            Button::outlined("reflow-reverse", &t, p.tr("Invertir", "Reverse"))
                .icon(Icon::Restore)
                .disabled(count < 2),
            Demo::reverse,
        ))
        .child(trigger(
            p,
            Button::outlined("reflow-add", &t, p.tr("Añadir tarjeta", "Add card"))
                .icon(Icon::Plus)
                .disabled(count >= MAX_CARDS),
            Demo::add_card,
        ))
        .child(trigger(
            p,
            Button::outlined("reflow-remove", &t, p.tr("Quitar", "Remove"))
                .icon(Icon::Trash)
                .disabled(count == 0),
            Demo::remove_card,
        ))
        .child(
            SegmentedControl::new(
                "reflow-layout",
                &t,
                [p.tr("Lista", "List"), p.tr("Cuadrícula", "Grid")],
            )
            .compact(true)
            .track(c.surface_2)
            .selected(usize::from(grid))
            .on_change(on_change(&p.this, |s, ix| {
                s.play();
                s.reflow.set_grid(ix == 1);
            })),
        );

    let flow = if grid {
        div().w_full().flex().flex_row().flex_wrap().gap(px(10.0))
    } else {
        div().w_full().flex().flex_col().gap(px(8.0))
    };

    let board = if items.is_empty() {
        div()
            .w_full()
            .min_h(px(96.0))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(13.0))
            .text_color(c.muted)
            .child(p.tr(
                "Sin tarjetas. Pulsa «Añadir tarjeta» para ver la entrada.",
                "No cards. Press “Add card” to see the entrance.",
            ))
            .into_any_element()
    } else {
        let children = items.iter().enumerate().map(|(ix, &entry)| {
            let key = SharedString::from(format!("reflow-card-{}", entry.id));
            reflow_item(&state, key, ix, card_element(p, entry, grid))
        });
        reflow_container(state.clone(), flow.children(children)).into_any_element()
    };

    let stage = well(p)
        .child(bar)
        .child(div().w_full().min_h(px(180.0)).child(board))
        .child(p.caption(format!(
            "{} ({} ms · Ease::Ratio(0.52))",
            p.tr(
                "Cada tarjeta conserva su flujo normal en Lista o Cuadrícula; al reordenar, añadir, quitar o cambiar de vista vuela desde su posición anterior y queda en 0 frames al asentarse.",
                "Each card keeps its normal flex/wrap layout in List or Grid; on reorder, add, remove or layout switch it flies from its previous position and settles at 0 idle frames.",
            ),
            REFLOW_DURATION.as_millis(),
        )));

    p.example(
        "Reflow (FLIP)",
        Some(p.tr(
            "reflow_container + reflow_item miden la posición relativa de cada clave en prepaint y compensan el salto mediante offset (620 ms, Ease::Ratio(0.52)); las tarjetas nuevas entran con ReflowEnter::Grow.",
            "reflow_container + reflow_item measure each key's relative position in prepaint and compensate layout jumps via offset (620 ms, Ease::Ratio(0.52)); new cards enter with ReflowEnter::Grow.",
        )),
        stage,
        None,
    )
}

pub fn blocks(g: &mut Gallery, p: &P) -> Vec<AnyElement> {
    vec![reflow_block(g, p)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_operations_mutate_cards_and_stay_within_bounds() {
        let mut demo = Demo::default();
        assert_eq!(demo.items.len(), INITIAL_CARDS);
        assert!(!demo.state.borrow().is_animating());

        let initial = demo.items.clone();
        demo.shuffle();
        assert_ne!(demo.items, initial);

        let before_rev = demo.items.clone();
        demo.reverse();
        let expected_rev: Vec<_> = before_rev.into_iter().rev().collect();
        assert_eq!(demo.items, expected_rev);

        demo.add_card();
        assert_eq!(demo.items.len(), INITIAL_CARDS + 1);
        assert_eq!(demo.items[0].id, INITIAL_CARDS as u64 + 1);

        demo.remove_card();
        assert_eq!(demo.items.len(), INITIAL_CARDS);

        while demo.items.len() < MAX_CARDS {
            demo.add_card();
        }
        demo.add_card();
        assert_eq!(demo.items.len(), MAX_CARDS);

        while !demo.items.is_empty() {
            demo.remove_card();
        }
        demo.remove_card();
        assert!(demo.items.is_empty());

        demo.set_grid(true);
        assert!(demo.grid);
    }
}
