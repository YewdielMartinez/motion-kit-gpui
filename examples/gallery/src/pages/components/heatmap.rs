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
            selected: Some(240),
        }
    }
}

fn demo_days_year() -> Vec<HeatmapDay> {
    const MONTH_DAYS: [usize; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let mut month = 0usize;
    let mut day_in_month = 0usize;
    (0..364usize)
        .map(|i| {
            let v = ((i * 7 + (i / 5) * 3) % 19) as u32;
            let val = if i % 6 == 0 { 0 } else { v };
            let date = format!("2026-{:02}-{:02}", month + 1, day_in_month + 1);
            day_in_month += 1;
            if day_in_month >= MONTH_DAYS[month] {
                day_in_month = 0;
                month = (month + 1) % 12;
            }
            HeatmapDay::new(format!("Sem {} · Día {}", i / 7 + 1, i % 7 + 1), val).date(date)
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

    let days = demo_days_year();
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
                .show_labels(true)
                .scrollable(true)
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
        .show_labels(false)
        .scrollable(false)
        .show_legend(false);

    p.section_page(
        p.tr(
            "Calendario de intensidad de actividad tipo GitHub (52 semanas con scroll horizontal, cabeceras de mes/días y tarjeta elevada de lectura).",
            "GitHub-style 52-week activity heatmap with horizontal scroll, month/weekday labels, and elevated readout card.",
        ),
        vec![
            p.example(
                p.tr("52 semanas con scroll horizontal", "52 weeks with horizontal scroll"),
                None,
                interactive,
                Some("heatmap"),
            ),
            p.example(p.tr("Compacto", "Compact"), None, compact, None),
        ],
    )
}
