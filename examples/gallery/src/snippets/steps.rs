//! Snippets of the `steps` page (compile-checked; see `snippets/mod.rs`).

use std::time::Instant;

use gpui::{Context, Entity, IntoElement, ParentElement, Render, Window, div};
use mk_theme::Theme;
use mk_ui::motion;
use mk_ui::steps::{StepDirection, StepIndicator, StepItem, StepLayout, Steps};

struct StepsSnippetState {
    current: usize,
    direction: StepDirection,
    changed_at: Option<Instant>,
    busy: bool,
}

impl Render for StepsSnippetState {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

fn steps_wizard(
    theme: &Theme,
    this: Entity<StepsSnippetState>,
    current: usize,
    direction: StepDirection,
    changed_at: Option<Instant>,
    busy: bool,
) -> impl IntoElement {
    let this_prev = this.clone();
    let this_next = this.clone();
    // [steps]
    Steps::new(
        "onboarding",
        theme,
        vec![
            StepItem::new("Cuenta").description("Credenciales"),
            StepItem::new("Espacio").description("Región y nombre"),
            StepItem::new("Confirmar").description("Resumen final"),
        ],
        current,
    )
    .layout(StepLayout::Horizontal)
    .direction(direction)
    .changed_at(changed_at)
    .busy(busy)
    .clickable_steps(true)
    .content_for(|ix| vec![div().child(format!("Contenido del paso {}", ix + 1)).into_any_element()])
    .on_select(move |ix, _, cx| {
        this.update(cx, |s, cx| {
            s.direction = if ix >= s.current {
                StepDirection::Forward
            } else {
                StepDirection::Backward
            };
            s.current = ix;
            s.changed_at = Some(motion::now());
            cx.notify();
        });
    })
    .on_prev(move |_, cx| {
        this_prev.update(cx, |s, cx| {
            s.current = s.current.saturating_sub(1);
            s.direction = StepDirection::Backward;
            s.changed_at = Some(motion::now());
            cx.notify();
        });
    })
    .on_next(move |_, cx| {
        this_next.update(cx, |s, cx| {
            if s.current < 2 {
                s.current += 1;
                s.direction = StepDirection::Forward;
                s.changed_at = Some(motion::now());
                cx.notify();
            }
        });
    })
    // [/]
}

fn step_indicator(theme: &Theme, current: usize) -> impl IntoElement {
    // [step-indicator]
    StepIndicator::new(
        "checkout-steps",
        theme,
        vec![
            StepItem::new("Cuenta").description("Credenciales"),
            StepItem::new("Espacio").description("Región y nombre"),
            StepItem::new("Confirmar").description("Resumen final"),
        ],
        current,
    )
    .layout(StepLayout::Horizontal)
    .clickable(true)
    // [/]
}
