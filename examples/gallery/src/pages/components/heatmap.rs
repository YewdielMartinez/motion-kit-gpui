//! heatmap page.

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::SegmentedControl;
use mk_ui::heatmap::{Heatmap, HeatmapDay, HeatmapPalette};

use crate::app::Gallery;
use crate::pages::P;

pub struct HeatmapPageState {
    palette_ix: usize,
    selected: Option<usize>,
}

impl Default for HeatmapPageState {
    fn default() -> Self {
        Self {
            palette_ix: 0,
            selected: Some(86),
        }
    }
}

fn demo_days() -> Vec<HeatmapDay> {
    (0..140usize)
        .map(|i| {
            let v = ((i * 7 + (i / 5) * 3) % 19) as u32;
            let val = if i % 6 == 0 { 0 } else { v };
            HeatmapDay::new(format!("Sem {} · Día {}", i / 7 + 1, i % 7 + 1), val)
        })
        .collect()
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let st = g.state::<HeatmapPageState>();
    let palette_ix = st.palette_ix;
    let selected = st.selected;
    let palette = if palette_ix == 0 {
        HeatmapPalette::Accent
    } else {
        HeatmapPalette::Success
    };

    let days = demo_days();
    let this_pal = p.this.clone();
    let this_sel = p.this.clone();

    let interactive = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div().flex().flex_row().items_center().gap(px(12.0)).child(
                SegmentedControl::new("hm-palette", t, ["Accent", "Success"])
                    .selected(palette_ix)
                    .on_change(move |ix, _, cx| {
                        this_pal.update(cx, |g, cx| {
                            g.state::<HeatmapPageState>().palette_ix = ix;
                            cx.notify();
                        });
                    }),
            ),
        )
        .child(
            Heatmap::new("hm-main", t, days.clone())
                .palette(palette)
                .weekday_labels(true)
                .selected(selected)
                .on_select(move |ix, _, cx| {
                    this_sel.update(cx, |g, cx| {
                        g.state::<HeatmapPageState>().selected = Some(ix);
                        cx.notify();
                    });
                }),
        );

    let compact = Heatmap::new("hm-compact", t, days.into_iter().take(49).collect())
        .palette(HeatmapPalette::Success)
        .cell_size(px(10.0))
        .cell_gap(px(2.0))
        .show_legend(false);

    p.section_page(
        p.tr(
            "Calendario de intensidad de actividad tipo GitHub (5 niveles), adaptable a claro, oscuro y OLED con lectura al señalar o seleccionar.",
            "GitHub-style 5-level activity heatmap adapting across light, dark, and OLED modes with hover/selection readout.",
        ),
        vec![
            p.example(
                p.tr("20 semanas interactivas", "20 interactive weeks"),
                None,
                interactive,
                Some("heatmap"),
            ),
            p.example(p.tr("Compacto", "Compact"), None, compact, None),
        ],
    )
}
