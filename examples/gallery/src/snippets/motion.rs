//! Snippets of the `motion` page (compile-checked; see `snippets/mod.rs`).

use std::time::Instant;

use gpui::{Context, Window, div, prelude::*, px, size};
use mk_theme::{Theme, motion};

fn motion_demo() -> impl IntoElement {
    // [motion]
    use gpui::{Animation, AnimationExt as _};

    div().size(px(12.0)).with_animation(
        "dot",
        Animation::new(motion::duration::BASE).with_easing(motion::SHEET.easing()),
        |dot, t| dot.ml(px(240.0 * t)),
    )
    // [/]
}

fn motion_web_curves() -> impl IntoElement {
    // [motion-web-curves]
    use gpui::{Animation, AnimationExt as _};
    use mk_theme::motion::{duration::web, ease};

    div().size(px(12.0)).with_animation(
        "dot",
        // `ease::ELASTIC` es la variable CSS `--mk-ease-elastic` (muestreada).
        Animation::new(web::BASE).with_easing(|t| ease::ELASTIC.solve(t)),
        |dot, t| dot.ml(px(240.0 * t)), // t pasa de 1.0: el rebote
    )
    // [/]
}

fn motion_gsap_elastic() -> impl IntoElement {
    // [motion-gsap-elastic]
    use gpui::{Animation, AnimationExt as _};
    use mk_theme::motion::duration::web;
    use mk_ui::motion::ELASTIC_WEB;

    // `ELASTIC_WEB` es el `elastic.out(1, .45)` exacto de GSAP (`core/gsap.ts`): pico ~1.24,
    // no el ~1.03 de `ease::ELASTIC`. Para otros parámetros: `elastic_out(a, p)` y `back_out(o)`.
    div().size(px(12.0)).with_animation(
        "dot",
        Animation::new(web::BASE).with_easing(|t| ELASTIC_WEB.solve(t)),
        |dot, t| dot.ml(px(240.0 * t)),
    )
    // [/]
}

fn motion_springs() -> impl IntoElement {
    // [motion-springs]
    use gpui::{Animation, AnimationExt as _};
    use mk_theme::motion::spring;

    let press = spring::PRESS;
    div().size(px(12.0)).with_animation(
        "dot",
        Animation::new(press.duration()).with_easing(move |t| press.solve(t)),
        |dot, t| dot.ml(px(240.0 * t)),
    )
    // [/]
}

fn motion_reduced() {
    // [motion-reduced]
    use mk_ui::motion::{MotionPreference, reduced_motion, set_motion_preference};

    // The settings layer: the app's own switch wins over the system one.
    set_motion_preference(MotionPreference::Reduce); // Full, or System to follow Windows
    // Every primitive reads the same answer and, under it, jumps to its final state.
    let _reduced = reduced_motion();
    // [/]
}

fn motion_tween() {
    // [motion-tween]
    use mk_ui::motion::{Tween, duration, ease};

    // In the entity: `thumb: Tween<f32>`.
    let mut thumb = Tween::new(0.0_f32);
    // On click: it starts from the value painted now, so interrupting never jumps.
    thumb.to(16.0, duration::BASE, ease::SWATCH);
    // In `render(window)`: `let x = thumb.tick(window);` paints `x` and asks for the next
    // frame only while it runs.
    // [/]
}

fn motion_spring_value() {
    // [motion-spring-value]
    use mk_theme::motion::spring;
    use mk_ui::motion::SpringValue;

    // In the entity: `x: SpringValue`.
    let mut x = SpringValue::new(0.0, spring::PRESS);
    // Retargeting mid-flight keeps the velocity (no kink).
    x.set_target(240.0);
    // In `render(window)`: `let px = x.tick(window);` integrates real time and stops asking
    // for frames once it has settled.
    // [/]
}

fn motion_stagger() {
    // [motion-stagger]
    use mk_ui::motion::{Stagger, ease, now};

    // One start instant for the whole list; every item derives its own progress.
    let started: Instant = now();
    let timing = Stagger::FORM;
    let elapsed = now().saturating_duration_since(started);
    let rows = 6;
    let heights: Vec<f32> = (0..rows)
        .map(|i| 8.0 + 56.0 * ease::SIGNATURE.solve(timing.progress(elapsed, i)))
        .collect();
    // Ask for frames only while the list is still landing.
    let landing = !timing.is_done(elapsed, rows);
    // [/]
    let _ = (heights, landing);
}

fn motion_flow_in() {
    // [motion-flow-in]
    use mk_ui::motion::{FlowIn, now};

    // One start instant for the whole surface; every item derives its own pose.
    let started: Instant = now();
    let entrance = FlowIn::palette(); // or FlowIn::menu() / FlowIn::form()
    let elapsed = now().saturating_duration_since(started);
    let items = 4;
    let pose = entrance.pose(0, items, elapsed);
    // Paint `pose.opacity` and the scale; ask for frames only while it is still running.
    let landing = entrance.running(items, elapsed);
    // [/]
    let _ = (pose.scale, landing);
}

fn motion_state_layer(theme: &Theme) -> impl IntoElement {
    // [motion-state-layer]
    use mk_ui::motion::{DISABLED_OPACITY, Interaction, elevation, state_layer};

    let c = theme.colors;
    let rest = c.surface_2;
    div()
        .id("tile")
        .bg(rest)
        .shadow(elevation::shadow(theme))
        // Instant, not animated (as on the web): 8 % on hover, 10 % on press.
        .hover(move |s| s.bg(state_layer(c.text, rest, Interaction::Hover)))
        .active(move |s| s.bg(state_layer(c.text, rest, Interaction::Press)))
        // A disabled control: `.opacity(DISABLED_OPACITY)`.
        .opacity(DISABLED_OPACITY)
    // [/]
}

fn motion_press(pressed_at: Option<Instant>) -> impl IntoElement {
    // [motion-press]
    use mk_ui::motion::press_squash;

    // On mouse down: `self.pressed_at = Some(now());`
    press_squash(
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child("Guardar"),
        size(px(160.0), px(48.0)), // the control's size at rest
        pressed_at,
    )
    // [/]
}

fn motion_shake(shaken_at: Option<Instant>) -> impl IntoElement {
    // [motion-shake]
    use mk_ui::motion::{SHAKE_FIELD_AMPLITUDE, SHAKE_FIELD_DURATION, shake, shake_with};

    // On a validation error: `self.shaken_at = Some(now());`
    let _error = shake(div().child("ana@correo"), shaken_at, 4.0);
    // A form field uses +-5 px in 300 ms.
    shake_with(
        div().child("alias"),
        shaken_at,
        SHAKE_FIELD_AMPLITUDE,
        SHAKE_FIELD_DURATION,
    )
    // [/]
}

fn motion_ring(theme: &Theme, pulsed_at: Option<Instant>) -> impl IntoElement {
    // [motion-ring]
    use mk_ui::motion::ring_pulse;

    // The highlighted element needs `relative()`; the ring fills its box.
    div()
        .relative()
        .rounded(px(10.0))
        .child("Cambios guardados")
        .child(ring_pulse(pulsed_at, theme.selected_fill()).rounded(px(10.0)))
    // [/]
}

fn motion_enter_exit(entered_at: Option<Instant>, leaving_since: Option<Instant>) {
    // [motion-enter-exit]
    use mk_ui::motion::{Enter, Exit, enter_sized, exit, exit_done};

    // The container keeps ONE `Option<Instant>`; each row passes its index (the stagger).
    let rows: Vec<_> = (0..4)
        .filter(|_| !exit_done(leaving_since)) // drop them once the exit has finished
        .map(|i| {
            exit(
                enter_sized(
                    div().size_full().child(format!("Fila {i}")),
                    Enter::Pop,
                    size(px(260.0), px(40.0)),
                    i,
                    entered_at,
                ),
                Exit::Left,
                leaving_since,
            )
        })
        .collect();
    // [/]
    let _ = rows;
}

fn motion_collapse(removed_at: Option<Instant>) {
    // [motion-collapse]
    use mk_ui::motion::{collapse, collapse_done};

    // The row is already out of the data; the fold only decorates its removal.
    if !collapse_done(removed_at) {
        let _row = collapse(
            div().h(px(46.0)).child("Factura 2041"),
            px(46.0), // natural height, padding and margins included
            removed_at,
        );
    }
    // [/]
}

fn motion_rolling_text(window: &Window, theme: &Theme) {
    // [motion-rolling-text]
    use mk_ui::motion::{NumberFormat, RollingText};

    // In the entity: `count: RollingText`.
    let mut count = RollingText::new("1,234").monospace(theme);
    // Only the cells that change roll (up when it grows, down when it shrinks).
    count.set(NumberFormat::EN.format(1239.0));
    // In `render(window)`: a `Div` you can keep styling.
    let _el = count.element(window);
    // The slot-text variant: `RollingText::slot("Guardar")`, then `.set("Guardado")`.
    // [/]
}

fn motion_tween_number(window: &Window) {
    // [motion-tween-number]
    use mk_ui::motion::{NumberFormat, TweenNumber};

    // In the entity: `balance: TweenNumber`.
    let mut balance =
        TweenNumber::new(1250.0).number_format(NumberFormat::ES.decimals(2).suffix(" €"));
    // The model changes now; the shown number counts to it from where it is.
    balance.to(13_595.67);
    // In `render(window)`: "1.250,00 €" ... "13.595,67 €"
    let _text = balance.text(window);
    // [/]
}

struct Tabs {
    selected: usize,
    pill: mk_ui::SlideIndicator,
}

impl Render for Tabs {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // [motion-slide-indicator]
        use mk_ui::motion::{IndicatorMotion, SlideIndicator};

        // Created once: `SlideIndicator::new()` (SWATCH, 450 ms) or, as a spring,
        // `SlideIndicator::with_motion(IndicatorMotion::DOCK_PILL)`.
        let _spring = SlideIndicator::with_motion(IndicatorMotion::DOCK_PILL);
        let theme = Theme::dark();
        self.pill.select(Some(self.selected));
        div()
            .relative()
            .flex()
            .gap(px(2.0))
            // First child: the pill, painted behind the options.
            .child(self.pill.layer(theme.selected_fill(), px(9.0)))
            .children(
                ["Sistema", "Oscuro", "Claro"]
                    .into_iter()
                    .enumerate()
                    .map(|(i, label)| {
                        div()
                            .id(("option", i))
                            .relative()
                            .px(px(14.0))
                            .child(self.pill.item(i)) // measures this option in prepaint
                            .child(label)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.selected = i; // the model changes at once
                                cx.notify();
                            }))
                    }),
            )
        // [/]
    }
}

struct Popover {
    morph: mk_ui::Morph,
    trigger: Option<gpui::Bounds<gpui::Pixels>>,
}

impl Render for Popover {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // [motion-morph]
        use gpui::{Bounds, point};

        // In the entity: `morph: Morph` and the trigger's measured bounds.
        let final_bounds = Bounds::new(point(px(0.0), px(48.0)), size(px(300.0), px(148.0)));
        // `tick` asks for frames only while the surface moves; `None` once it has folded back.
        let surface = self.morph.tick(window, self.trigger, final_bounds).map(|f| {
            div()
                .absolute()
                .left(f.rect.origin.x)
                .top(f.rect.origin.y)
                .w(f.rect.size.width)
                .h(f.rect.size.height)
                .overflow_hidden()
                .child(div().opacity(f.content_opacity).child("Apariencia"))
        });
        div()
            .id("trigger")
            .child("Abrir")
            .on_click(cx.listener(|this, _, _, cx| {
                this.morph.open(); // or `close()`; the model flips at once
                cx.notify();
            }))
            .children(surface)
        // [/]
    }
}

fn motion_burst(theme: &Theme, burst_at: Option<Instant>) -> impl IntoElement {
    // [motion-burst]
    use mk_ui::motion::Burst;

    // On click: `self.burst_at = Some(now());`. The canvas fills its parent and bursts from the
    // centre; it paints nothing (and asks for nothing) after 680 ms.
    div()
        .relative()
        .size(px(56.0))
        .child(Burst::themed(theme).started(burst_at))
    // [/]
}

fn motion_draw_path(theme: &Theme, checked_at: Option<Instant>) -> impl IntoElement {
    // [motion-draw-path]
    use mk_ui::motion::{DrawMode, DrawPath, duration, ease};

    let c = theme.colors;
    // `None` is "at rest, fully drawn": a box checked long ago needs no state.
    let _check = DrawPath::check(c.on_accent_strong)
        .width(px(2.5))
        .animate(checked_at, duration::BASE, ease::SIGNATURE);
    // Any SVG path: a trunk and two branches, drawn one after the other.
    div().relative().size(px(72.0)).child(
        DrawPath::svg(24.0, 24.0, "M6 3 V21 M6 9 H20 M6 16 H17", c.accent)
            .mode(DrawMode::Sequential)
            .animate(checked_at, duration::SLOW, ease::SIGNATURE),
    )
    // [/]
}

fn motion_confetti(
    theme: &Theme,
    done_at: Option<Instant>,
    celebrations: u64,
) -> impl IntoElement {
    // [motion-confetti]
    use mk_ui::motion::Confetti;

    // A different seed per celebration so two throws do not look the same.
    div()
        .relative()
        .size(px(200.0))
        .overflow_hidden()
        .child(Confetti::themed(theme).seed(celebrations).started(done_at))
    // [/]
}
