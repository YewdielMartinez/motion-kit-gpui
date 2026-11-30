//! Cifras y texto: `RollingText` (digits and slot-text) and `TweenNumber` (counters).

use gpui::{AnyElement, FontWeight, Window, div, prelude::*, px};
use mk_ui::motion::{NumberFormat, RollingText, TweenNumber};

use super::{State, controls, play, well};
use crate::app::Gallery;
use crate::pages::P;

/// The words of the slot-text demo.
const WORDS: [&str; 5] = ["Guardar", "Guardando", "Guardado", "Error", "Reintentar"];

pub struct Demo {
    count: i64,
    digits: RollingText,
    balance: f64,
    money: TweenNumber,
    word: usize,
    slot: RollingText,
    seed: u64,
}

impl Default for Demo {
    fn default() -> Self {
        Self {
            count: 1234,
            digits: RollingText::new(NumberFormat::EN.format(1234.0)),
            balance: 1250.0,
            money: TweenNumber::new(1250.0)
                .number_format(NumberFormat::ES.decimals(2).suffix(" €")),
            word: 0,
            slot: RollingText::slot(WORDS[0]),
            seed: 0x9E37_79B9_7F4A_7C15,
        }
    }
}

impl Demo {
    /// xorshift64*: a small deterministic generator for the "random" buttons.
    fn rand(&mut self, below: u64) -> u64 {
        self.seed ^= self.seed >> 12;
        self.seed ^= self.seed << 25;
        self.seed ^= self.seed >> 27;
        self.seed.wrapping_mul(0x2545_F491_4F6C_DD1D) % below.max(1)
    }

    fn set_count(&mut self, count: i64) {
        self.count = count.clamp(0, 999_999_999);
        self.digits.set(NumberFormat::EN.format(self.count as f64));
    }

    fn set_balance(&mut self, balance: f64) {
        self.balance = balance.max(0.0);
        self.money.to(self.balance);
    }
}

/// Applies `f` to `r` keeping its running state (the builders consume the value).
fn restyle(r: &mut RollingText, f: impl FnOnce(RollingText) -> RollingText) {
    let old = std::mem::replace(r, RollingText::new(""));
    *r = f(old);
}

/// A big number in a well.
fn display(p: &P, el: impl IntoElement) -> gpui::Div {
    let c = p.t.colors;
    div()
        .h(px(64.0))
        .px(px(20.0))
        .rounded(px(12.0))
        .bg(c.surface_2)
        .flex_none()
        .flex()
        .items_center()
        .child(el)
}

fn digits_block(g: &mut Gallery, p: &P, window: &Window) -> AnyElement {
    let t = p.t;
    let (el, count) = {
        let d = &mut g.state::<State>().text;
        restyle(&mut d.digits, |r| {
            r.monospace(&t)
                .text_size(px(36.0))
                .line_height(px(44.0))
                .font_weight(FontWeight::SEMIBOLD)
        });
        (d.digits.element(window), d.count)
    };
    let step = |id: &'static str, label: &'static str, delta: i64| {
        play(p, id, label, move |s| {
            let n = s.text.count + delta;
            s.text.set_count(n);
        })
    };
    let stage = well(p)
        .child(
            controls(16.0)
                .child(display(p, el))
                .child(p.caption(format!("count = {count}")).whitespace_nowrap()),
        )
        .child(
            controls(8.0)
                .child(step("digits-minus", "−1", -1))
                .child(step("digits-plus", "+1", 1))
                .child(step("digits-minus-100", "−100", -100))
                .child(step("digits-plus-100", "+100", 100))
                .child(play(p, "digits-random", p.tr("Aleatorio", "Random"), |s| {
                    let n = s.text.rand(100_000) as i64;
                    s.text.set_count(n);
                }))
                .child(play(p, "digits-carry", "999 → 1,000", |s| {
                    s.text.set_count(999);
                    s.text.digits.jump_to("999");
                    s.text.set_count(1000);
                })),
        )
        .child(p.caption(p.tr(
            "Solo ruedan las cifras que cambian (1,234 → 1,239 mueve una celda); sube hacia arriba si el número crece y hacia abajo si baja. Las cifras son tabulares: el número no se desplaza de lado.",
            "Only the digits that change roll (1,234 → 1,239 moves one cell); up when the number grows, down when it shrinks. Digits are tabular: the number never shifts sideways.",
        )));
    p.example(
        "RollingText · rollDigits",
        Some(p.tr(
            "Cifras que ruedan con escalonado de 30 ms por celda (500 ms, SIGNATURE). Sin desenfoque (gpui no tiene filtros): se desplazan y se funden.",
            "Digits that roll with a 30 ms stagger per cell (500 ms, SIGNATURE). No blur (gpui has no filters): they slide and fade.",
        )),
        stage,
        Some("motion-rolling-text"),
    )
}

fn slot_block(g: &mut Gallery, p: &P, window: &Window) -> AnyElement {
    let t = p.t;
    let el = {
        let d = &mut g.state::<State>().text;
        restyle(&mut d.slot, |r| {
            r.themed(&t)
                .text_size(px(22.0))
                .line_height(px(30.0))
                .font_weight(FontWeight::MEDIUM)
        });
        d.slot.element(window)
    };
    let stage = well(p)
        .child(
            controls(16.0).child(display(p, el).w(px(240.0))).child(play(
                p,
                "slot-next",
                p.tr("Siguiente palabra", "Next word"),
                |s| {
                    s.text.word = (s.text.word + 1) % WORDS.len();
                    let w = WORDS[s.text.word];
                    s.text.slot.set(w);
                },
            )),
        )
        .child(p.caption(p.tr(
            "Las letras que no cambian se quedan quietas; las demás ruedan con 45 ms entre celdas (300 ms, SLOT).",
            "Letters that do not change stay put; the others roll 45 ms apart (300 ms, SLOT).",
        )));
    p.example(
        "RollingText::slot · slot-text",
        Some(p.tr(
            "La variante de texto: alineada a la izquierda y con letras. Útil para estados de botón (Guardar → Guardado).",
            "The text variant: left-aligned, with letters. Handy for button states (Save → Saved).",
        )),
        stage,
        None,
    )
}

fn number_block(g: &mut Gallery, p: &P, window: &Window) -> AnyElement {
    let t = p.t;
    let (text, target) = {
        let d = &g.state::<State>().text;
        (d.money.text(window), d.balance)
    };
    let step = |id: &'static str, label: &'static str, delta: f64| {
        play(p, id, label, move |s| {
            let b = s.text.balance + delta;
            s.text.set_balance(b);
        })
    };
    let shown = div()
        .font_family(t.typography.mono_family)
        .text_size(px(32.0))
        .font_weight(FontWeight::SEMIBOLD)
        .whitespace_nowrap()
        .child(text);
    let stage = well(p)
        .child(
            controls(16.0)
                .child(display(p, shown).min_w(px(240.0)))
                .child(
                    p.caption(format!("→ {}", NumberFormat::ES.decimals(2).format(target)))
                        .whitespace_nowrap(),
                ),
        )
        .child(
            controls(8.0)
                .child(step("money-minus", "−250", -250.0))
                .child(step("money-plus", "+250", 250.0))
                .child(step("money-plus-big", "+12.345,67", 12_345.67))
                .child(play(p, "money-random", p.tr("Aleatorio", "Random"), |s| {
                    let n = s.text.rand(5_000_000) as f64 / 100.0;
                    s.text.set_balance(n);
                })),
        )
        .child(p.caption(p.tr(
            "Cuenta hasta el valor nuevo (0,6 s, FLOW) y siempre continúa desde lo que se ve: pulsa varias veces seguidas. El formato lo pone NumberFormat con los separadores del idioma (aquí es: 1.234,50 €).",
            "It counts to the new value (0.6 s, FLOW) and always continues from what is shown: press several times in a row. NumberFormat adds the locale separators (here es: 1.234,50 €).",
        )));
    p.example(
        "TweenNumber · countTo",
        Some(p.tr(
            "Un contador que interpola un número y lo formatea en cada frame. El modelo (target) cambia al instante; el número mostrado lo sigue.",
            "A counter that interpolates a number and formats it every frame. The model (target) changes at once; the shown number follows.",
        )),
        stage,
        Some("motion-tween-number"),
    )
}

pub fn blocks(g: &mut Gallery, p: &P, window: &mut Window) -> Vec<AnyElement> {
    vec![
        digits_block(g, p, window),
        slot_block(g, p, window),
        number_block(g, p, window),
    ]
}
