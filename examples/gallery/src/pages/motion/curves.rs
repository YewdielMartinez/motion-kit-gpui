//! The curves: the five desktop curves (`mk_theme::motion`) and the 29 of the web kit
//! (`mk_theme::motion::ease::ALL`), each with its plot and a ball that plays it.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, AnyElement, Div, ElementId, FontWeight, IntoElement,
    SharedString, div, prelude::*, px,
};
use mk_theme::motion::{self, CubicBezier, Ease, duration::web, ease};
use mk_ui::{Button, Icon, SegmentedControl};

use super::{State, card, on_change, on_click};
use crate::app::Gallery;
use crate::pages::P;

/// Desktop curves: token, name, use (es, en).
const CURVES: [(CubicBezier, &str, &str, &str); 5] = [
    (
        motion::CLICK,
        "CLICK",
        "Rebote corto al pulsar (escala 0,97 → 1).",
        "Short bounce on press (scale 0.97 → 1).",
    ),
    (
        motion::POP,
        "POP",
        "Entrada de popovers y menús, con un leve sobrepaso.",
        "Popovers and menus coming in, with a slight overshoot.",
    ),
    (
        motion::SHEET,
        "SHEET",
        "Hojas y paneles que se deslizan: rápido al inicio, suave al final.",
        "Sliding sheets and panels: fast start, soft landing.",
    ),
    (
        motion::WIPE,
        "WIPE",
        "Barridos de progreso y cambios de pestaña.",
        "Progress wipes and tab changes.",
    ),
    (
        motion::SHAKE,
        "SHAKE",
        "Sacudida de error (campo inválido).",
        "Error shake (invalid field).",
    ),
];

/// Playback speeds of the desktop curves: the three tokens and a slow one to see the shape.
const SPEEDS: [(Duration, &str); 4] = [
    (motion::duration::FAST, "FAST · 120 ms"),
    (motion::duration::BASE, "BASE · 200 ms"),
    (motion::duration::SLOW, "SLOW · 320 ms"),
    (Duration::from_millis(1200), "1,2 s"),
];

/// Playback speeds of the web curves and springs: the web kit's three durations and a slow one.
pub(super) const WEB_SPEEDS: [(Duration, &str); 4] = [
    (web::FAST, "FAST · 250 ms"),
    (web::BASE, "BASE · 450 ms"),
    (web::SLOW, "SLOW · 700 ms"),
    (Duration::from_millis(1200), "1,2 s"),
];

/// Pixel-dot plot of `f` over progress 0..=1 on `ymin..=ymax`, with dotted guides at 0 and 1.
pub(super) fn plot(p: &P, w: f32, h: f32, (ymin, ymax): (f32, f32), f: impl Fn(f32) -> f32) -> Div {
    let c = p.t.colors;
    let to_y = |v: f32| h - (v - ymin) / (ymax - ymin) * h;
    let mut plot = div()
        .relative()
        .w(px(w))
        .h(px(h))
        .flex_none()
        .rounded(px(10.0))
        .bg(c.surface_2);
    // Guides at 0 and 1: dotted, pixel style.
    for v in [0.0_f32, 1.0] {
        for k in 0..(w as usize / 6) {
            plot = plot.child(
                div()
                    .absolute()
                    .left(px(k as f32 * 6.0 + 2.0))
                    .top(px(to_y(v).round()))
                    .w(px(2.0))
                    .h(px(1.0))
                    .bg(c.outline_soft),
            );
        }
    }
    let n = 33;
    for k in 0..n {
        let x = k as f32 / (n - 1) as f32;
        let y = f(x);
        plot = plot.child(
            div()
                .absolute()
                .left(px((8.0 + x * (w - 19.0)).round()))
                .top(px((to_y(y) - 1.5).round()))
                .size(px(3.0))
                .bg(c.accent),
        );
    }
    plot
}

/// Y range that holds the whole curve plus the 0 and 1 guides, with a little air.
pub(super) fn range_of(f: impl Fn(f32) -> f32) -> (f32, f32) {
    let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
    for k in 0..=64 {
        let y = f(k as f32 / 64.0);
        lo = lo.min(y);
        hi = hi.max(y);
    }
    let air = (hi - lo) * 0.08;
    (lo - air, hi + air)
}

/// A track with a ball that travels `travel` px while `easing` plays over `dur`. `runs == 0`
/// leaves the ball at rest; every new run restarts it (a one-shot: nothing is scheduled after it).
pub(super) fn track(
    p: &P,
    id: String,
    width: f32,
    travel: f32,
    runs: usize,
    dur: Duration,
    easing: impl Fn(f32) -> f32 + 'static,
) -> AnyElement {
    let c = p.t.colors;
    let ball = div()
        .absolute()
        .top(px(9.0))
        .left(px(0.0))
        .size(px(14.0))
        .rounded(px(4.0))
        .bg(c.accent);
    let ball: AnyElement = if runs == 0 {
        ball.into_any_element()
    } else {
        ball.with_animation(
            ElementId::Name(SharedString::from(format!("{id}-{runs}"))),
            Animation::new(dur).with_easing(easing),
            move |el, v| el.left(px(v * travel)),
        )
        .into_any_element()
    };
    div()
        .relative()
        .w(px(width))
        .h(px(32.0))
        .flex_none()
        .rounded(px(8.0))
        .bg(c.surface_2)
        .child(
            div()
                .absolute()
                .top(px(15.0))
                .left(px(7.0))
                .w(px(width - 14.0))
                .h(px(2.0))
                .bg(c.surface_3),
        )
        .child(ball)
        .into_any_element()
}

fn mono(p: &P, size: f32) -> Div {
    div()
        .whitespace_nowrap()
        .font_family(p.t.typography.mono_family)
        .text_size(px(size))
}

/// The desktop curves, the layout the page always had.
fn desktop(g: &mut Gallery, p: &P) -> AnyElement {
    let t = p.t;
    let c = t.colors;
    let st = g.state::<State>();
    let speed = st.speed.min(SPEEDS.len() - 1);
    let runs = st.runs;
    let dur = SPEEDS[speed].0;
    let plot_w = 136.0;
    let plot_h = 88.0;
    let travel = (p.width - 48.0 - plot_w - 24.0 - 16.0 - 140.0).clamp(120.0, 420.0);
    let speed_ctl = SegmentedControl::new("motion-speed", &t, SPEEDS.map(|s| s.1))
        .compact(p.width < 640.0)
        .track(c.surface_2)
        .selected(speed)
        .on_change(on_change(&p.this, |s, ix| s.speed = ix));
    let play_all = Button::tonal("motion-all", &t, p.tr("Reproducir todas", "Play all"))
        .icon(Icon::Send)
        .on_click(on_click(&p.this, |s| {
            s.play();
            for r in &mut s.runs {
                *r += 1;
            }
        }));

    let rows = CURVES.iter().enumerate().map(|(i, (curve, name, es, en))| {
        let curve = *curve;
        // Plot: y from -0.25 to 1.5 (CLICK and SHAKE overshoot).
        let plot = plot(p, plot_w, plot_h, (-0.25, 1.5), |x| curve.solve(x));
        let ball = track(
            p,
            format!("mv-{i}"),
            travel + 14.0,
            travel,
            runs[i],
            dur,
            curve.easing(),
        );
        let play = Button::ghost(format!("play-{i}"), &t, p.tr("Reproducir", "Play"))
            .icon(Icon::Send)
            .on_click(on_click(&p.this, move |s| {
                s.play();
                s.runs[i] += 1;
            }));
        let info = div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .min_w(px(180.0))
            .flex_1()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        mono(p, 13.0)
                            .font_weight(FontWeight::MEDIUM)
                            .child(format!("motion::{name}")),
                    )
                    .child(mono(p, 11.0).text_color(c.muted).child(format!(
                        "({}, {}, {}, {})",
                        curve.x1, curve.y1, curve.x2, curve.y2
                    ))),
            )
            .child(p.caption(p.l.t(es, en)))
            .child(
                div()
                    .pt(px(8.0))
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(12.0))
                    .child(ball)
                    .child(play),
            );
        div()
            .p(px(12.0))
            .rounded(px(14.0))
            .bg(c.surface_0)
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(24.0))
            .child(plot)
            .child(info)
    });
    let stage = div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div()
                .pb(px(8.0))
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(12.0))
                .child(speed_ctl)
                .child(play_all),
        )
        .children(rows);
    p.example(
        p.tr("Curvas", "Curves"),
        Some(p.tr(
            "Curvas cúbicas de mk_theme::motion y duraciones FAST / BASE / SLOW.",
            "Cubic curves from mk_theme::motion and FAST / BASE / SLOW durations.",
        )),
        stage,
        Some("motion"),
    )
}

/// What a web curve is made of, for its caption.
fn describe(e: &Ease) -> String {
    match e {
        Ease::Cubic(c) => format!("({}, {}, {}, {})", c.x1, c.y1, c.x2, c.y2),
        Ease::Linear(l) => format!("linear() · {} pts", l.points.len()),
        Ease::Ratio(r) => format!("springPath({r})"),
        Ease::Power(p) => {
            let dir = match p.dir {
                mk_ui::motion::PowerDir::In => "in",
                mk_ui::motion::PowerDir::Out => "out",
                mk_ui::motion::PowerDir::InOut => "inOut",
            };
            format!("power{}.{dir}", p.n)
        }
    }
}

/// The 29 curves of the web kit as a wrapping grid of cards.
fn web_curves(g: &mut Gallery, p: &P) -> AnyElement {
    let t = p.t;
    let c = t.colors;
    let st = g.state::<State>();
    let speed = st.web_speed.min(WEB_SPEEDS.len() - 1);
    let runs = st.web_runs;
    let dur = WEB_SPEEDS[speed].0;
    let (_, w) = Gallery::grid(p.width - 48.0, 210.0, 12.0);
    let speed_ctl = SegmentedControl::new("motion-web-speed", &t, WEB_SPEEDS.map(|s| s.1))
        .compact(p.width < 640.0)
        .track(c.surface_2)
        .selected(speed)
        .on_change(on_change(&p.this, |s, ix| s.web_speed = ix));
    let play_all = Button::tonal("motion-web-all", &t, p.tr("Reproducir todas", "Play all"))
        .icon(Icon::Send)
        .on_click(on_click(&p.this, |s| {
            s.play();
            for r in &mut s.web_runs {
                *r += 1;
            }
        }));
    // The 29 CSS-sampled curves plus the exact GSAP `elastic.out(1, .45)` the web uses by name
    // (`core/gsap.ts:9`), whose overshoot differs from `ease::ELASTIC` (the `--mk-ease-elastic`).
    type Curve = std::rc::Rc<dyn Fn(f32) -> f32>;
    let gsap_entry: (String, String, Curve) = (
        "motion::ELASTIC_WEB".to_string(),
        "GSAP elastic.out(1, 0.45)".to_string(),
        std::rc::Rc::new(|x: f32| mk_ui::motion::ELASTIC_WEB.solve(x)),
    );
    let entries = ease::ALL
        .iter()
        .map(|(name, e)| {
            let e = *e;
            let curve: Curve = std::rc::Rc::new(move |x: f32| e.solve(x));
            (
                format!("ease::{}", name.to_uppercase()),
                describe(&e),
                curve,
            )
        })
        .chain(std::iter::once(gsap_entry));
    let cards = entries.enumerate().map(|(i, (name, desc, e))| {
        let range = range_of(|x| e(x));
        let inner = w - 24.0;
        // The ball overshoots up to 1.4 times its travel without leaving the track.
        let travel = ((inner - 14.0) / 1.45).floor();
        let play = Button::ghost(format!("web-play-{i}"), &t, p.tr("Reproducir", "Play"))
            .icon(Icon::Send)
            .on_click(on_click(&p.this, move |s| {
                s.play();
                s.web_runs[i] += 1;
            }));
        card(p, w)
            .child(plot(p, inner, 72.0, range, |x| e(x)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(mono(p, 12.0).font_weight(FontWeight::MEDIUM).child(name))
                    .child(
                        mono(p, 10.5)
                            .text_color(c.muted)
                            .overflow_hidden()
                            .child(desc),
                    ),
            )
            .child(track(
                p,
                format!("web-{i}"),
                inner,
                travel,
                runs[i],
                dur,
                move |x| e(x),
            ))
            .child(div().flex().child(play))
    });
    let stage = div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div()
                .pb(px(8.0))
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(12.0))
                .child(speed_ctl)
                .child(play_all),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(px(12.0))
                .children(cards),
        );
    p.example(
        p.tr("Curvas del kit web (29 + GSAP)", "Web kit curves (29 + GSAP)"),
        Some(p.tr(
            "mk_theme::motion::ease::ALL: las curvas de motion-kit, generadas desde tokens.css, y `motion::ELASTIC_WEB` (el `elastic.out(1, .45)` exacto de GSAP, distinto de `ease::ELASTIC`, que es la variable CSS). Las que se pasan de 1 (elastic, click, pop...) sobrepasan el destino en la bola y en la gráfica; la duración es la del selector.",
            "mk_theme::motion::ease::ALL: the motion-kit curves, generated from tokens.css, plus `motion::ELASTIC_WEB` (the exact GSAP `elastic.out(1, .45)`, not the same as `ease::ELASTIC`, which is the CSS variable). The ones that go past 1 (elastic, click, pop...) overshoot the target in the ball and in the plot; the duration is the one of the selector.",
        )),
        stage,
        Some("motion-web-curves"),
    )
}

pub fn blocks(g: &mut Gallery, p: &P) -> Vec<AnyElement> {
    vec![desktop(g, p), web_curves(g, p)]
}
