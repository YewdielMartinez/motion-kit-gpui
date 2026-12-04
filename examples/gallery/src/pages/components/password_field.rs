//! password_field page.

use gpui::{AnyElement, Context, Entity, Window, div, prelude::*, px};
use mk_theme::Theme;
use mk_ui::PasswordField;

use crate::app::Gallery;
use crate::pages::P;

#[derive(Default)]
struct State {
    basic: Option<Entity<PasswordField>>,
    required: Option<Entity<PasswordField>>,
    long: Option<Entity<PasswordField>>,
    disabled: Option<Entity<PasswordField>>,
    last_theme: Option<Theme>,
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    cx: &mut Context<Gallery>,
) -> AnyElement {
    let theme = p.t;
    let (basic, required, long, disabled, last_theme) = {
        let st = g.state::<State>();
        (
            st.basic.clone(),
            st.required.clone(),
            st.long.clone(),
            st.disabled.clone(),
            st.last_theme,
        )
    };
    let basic = basic.unwrap_or_else(|| cx.new(|cx| PasswordField::new("pw-basic", theme, cx)));
    let required = required.unwrap_or_else(|| {
        cx.new(|cx| PasswordField::new("pw-required", theme, cx).require_score(3))
    });
    let long = long
        .unwrap_or_else(|| cx.new(|cx| PasswordField::new("pw-long", theme, cx).min_length(12)));
    let disabled = disabled.unwrap_or_else(|| {
        cx.new(|cx| {
            let mut f = PasswordField::new("pw-off", theme, cx).disabled(true);
            f.set_text("Hunter2!secret", cx);
            f
        })
    });
    if last_theme != Some(theme) {
        for f in [&basic, &required, &long, &disabled] {
            f.update(cx, |f, cx| f.set_theme(theme, cx));
        }
    }
    {
        let st = g.state::<State>();
        st.basic = Some(basic.clone());
        st.required = Some(required.clone());
        st.long = Some(long.clone());
        st.disabled = Some(disabled.clone());
        st.last_theme = Some(theme);
    }

    let w = 360.0_f32.min(p.width - 48.0);
    let cell = |label: &'static str, f: &Entity<PasswordField>| {
        div()
            .w(px(w))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(f.clone())
            .child(p.caption(label))
    };

    let live = p
        .row(24.0)
        .child(cell(
            p.tr(
                "Escribe: barras, etiqueta y comprobaciones en vivo",
                "Type: bars, label and checks live",
            ),
            &basic,
        ))
        .child(cell(
            p.tr(
                "require_score(3) · inválido hasta «Fuerte»",
                "require_score(3) · invalid until \"Strong\"",
            ),
            &required,
        ));
    let variants = p.row(24.0).child(cell("min_length(12)", &long)).child(cell(
        p.tr("Deshabilitado · 0.38", "Disabled · 0.38"),
        &disabled,
    ));

    p.section_page(
        p.tr(
            "TextField con ojo mostrar/ocultar (icono 0.7→1 en 0.35 s) y medidor de fuerza: cuatro barras scaleX 0→1 en 0.35 s escalonadas 70 ms (al bajar 0.2 s cada 40 ms), etiqueta de nivel en fundido cruzado y comprobaciones con check que se dibuja. Misma puntuación que score.ts.",
            "TextField with a show/hide eye (icon 0.7→1 in 0.35 s) and a strength meter: four bars scaleX 0→1 in 0.35 s staggered 70 ms (falling 0.2 s each 40 ms), a cross-fading level label and checks with a drawn tick. Same scoring as score.ts.",
        ),
        vec![
            p.example(
                p.tr("Medidor en vivo", "Live meter"),
                None,
                live,
                Some("password-field"),
            ),
            p.example(
                p.tr("Longitud y estados", "Length & states"),
                None,
                variants,
                Some("password-field-variants"),
            ),
        ],
    )
}
