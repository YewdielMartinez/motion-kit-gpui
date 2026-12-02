//! Snippets of the `number_stepper` page (compile-checked; see `snippets/mod.rs`).

use gpui::{Context, Entity, IntoElement, Render, Window, div};
use mk_theme::Theme;
use mk_ui::{ButtonSize, NumberStepper};

struct StepperSnippetState {
    quantity: i64,
}

impl Render for StepperSnippetState {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

fn number_stepper(
    theme: &Theme,
    this: Entity<StepperSnippetState>,
    quantity: i64,
) -> impl IntoElement {
    // [number-stepper]
    NumberStepper::new("qty-stepper", theme, quantity)
        .range(0, 99)
        .step(1)
        .size(ButtonSize::Md)
        .on_change(move |next, _, cx| {
            this.update(cx, |s, cx| {
                s.quantity = next;
                cx.notify();
            });
        })
    // [/]
}
