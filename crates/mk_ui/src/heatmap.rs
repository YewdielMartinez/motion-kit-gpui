//! `Heatmap`: GitHub-style activity calendar grid with 5 intensity levels, column-major week
//! layout, interactive hover/selection summary, and legend.
//!
//! ```ignore
//! Heatmap::new("activity-map", &theme, days)
//!     .rows(7)
//!     .palette(HeatmapPalette::Success)
//!     .on_select(|ix, _, cx| { /* inspect day */ })
//! ```

use std::rc::Rc;

use gpui::{
    App, Div, ElementId, FontWeight, IntoElement, ParentElement, Pixels, RenderOnce, SharedString,
    StyleRefinement, Styled, Window, div, prelude::*, px,
};
use mk_theme::{Rgba, Theme};

use crate::focus;
use crate::layout_probe::{self, BoxKind};

type DaySelectFn = Rc<dyn Fn(usize, &mut Window, &mut App) + 'static>;

/// One day cell inside a [`Heatmap`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeatmapDay {
    pub label: SharedString,
    pub value: u32,
}

impl HeatmapDay {
    pub fn new(label: impl Into<SharedString>, value: u32) -> Self {
        Self {
            label: label.into(),
            value,
        }
    }
}

/// Color scale used by [`Heatmap`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HeatmapPalette {
    #[default]
    Accent,
    Success,
}

/// Maps `value` into intensity level `0..=4` against `max_value`.
///
/// ```
/// use mk_ui::heatmap::heatmap_level;
///
/// assert_eq!(heatmap_level(0, 20), 0);
/// assert_eq!(heatmap_level(2, 20), 1);
/// assert_eq!(heatmap_level(20, 20), 4);
/// ```
pub fn heatmap_level(value: u32, max_value: u32) -> u8 {
    if value == 0 {
        return 0;
    }
    let denom = max_value.max(1) as f32;
    let ratio = (value as f32 / denom).clamp(0.0, 1.0);
    if ratio <= 0.25 {
        1
    } else if ratio <= 0.50 {
        2
    } else if ratio <= 0.75 {
        3
    } else {
        4
    }
}

fn lerp_rgba(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let t = t.clamp(0.0, 1.0);
    Rgba {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
}

/// Resolves the fill color for intensity `level` (`0..=4`) in light, dark, and OLED modes.
///
/// ```
/// use mk_theme::Theme;
/// use mk_ui::heatmap::{HeatmapPalette, heatmap_level_color};
///
/// let t = Theme::dark();
/// assert_eq!(heatmap_level_color(&t, HeatmapPalette::Accent, 0), t.colors.surface_2);
/// ```
pub fn heatmap_level_color(theme: &Theme, palette: HeatmapPalette, level: u8) -> Rgba {
    let c = theme.colors;
    if level == 0 {
        return c.surface_2;
    }
    let base = match palette {
        HeatmapPalette::Accent => c.accent,
        HeatmapPalette::Success => c.success,
    };
    let factor = match level {
        1 => 0.28,
        2 => 0.50,
        3 => 0.74,
        _ => 1.0,
    };
    lerp_rgba(c.surface_2, base, factor)
}

/// Column-major activity heatmap calendar with hover/selection readout and intensity legend.
#[derive(IntoElement)]
pub struct Heatmap {
    base: Div,
    id: ElementId,
    theme: Theme,
    days: Vec<HeatmapDay>,
    rows: usize,
    cell_size: Pixels,
    cell_gap: Pixels,
    radius: Pixels,
    palette: HeatmapPalette,
    max_value: Option<u32>,
    selected: Option<usize>,
    show_legend: bool,
    less_label: SharedString,
    more_label: SharedString,
    weekday_labels: bool,
    focusable: bool,
    on_select: Option<DaySelectFn>,
}

impl Heatmap {
    pub fn new(id: impl Into<ElementId>, theme: &Theme, days: Vec<HeatmapDay>) -> Self {
        Self {
            base: div().flex().flex_col().min_w_0(),
            id: id.into(),
            theme: *theme,
            days,
            rows: 7,
            cell_size: px(12.0),
            cell_gap: px(3.0),
            radius: px(3.0),
            palette: HeatmapPalette::Accent,
            max_value: None,
            selected: None,
            show_legend: true,
            less_label: SharedString::new_static("Menos"),
            more_label: SharedString::new_static("Más"),
            weekday_labels: false,
            focusable: true,
            on_select: None,
        }
    }

    pub fn rows(mut self, rows: usize) -> Self {
        self.rows = rows.max(1);
        self
    }

    pub fn cell_size(mut self, size: Pixels) -> Self {
        self.cell_size = size.max(px(6.0));
        self
    }

    pub fn cell_gap(mut self, gap: Pixels) -> Self {
        self.cell_gap = gap.max(px(1.0));
        self
    }

    pub fn radius(mut self, radius: Pixels) -> Self {
        self.radius = radius;
        self
    }

    pub fn palette(mut self, palette: HeatmapPalette) -> Self {
        self.palette = palette;
        self
    }

    pub fn max_value(mut self, max_value: Option<u32>) -> Self {
        self.max_value = max_value;
        self
    }

    pub fn selected(mut self, selected: Option<usize>) -> Self {
        self.selected = selected;
        self
    }

    pub fn show_legend(mut self, show: bool) -> Self {
        self.show_legend = show;
        self
    }

    pub fn legend_labels(
        mut self,
        less: impl Into<SharedString>,
        more: impl Into<SharedString>,
    ) -> Self {
        self.less_label = less.into();
        self.more_label = more.into();
        self
    }

    pub fn weekday_labels(mut self, show: bool) -> Self {
        self.weekday_labels = show;
        self
    }

    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    pub fn on_select(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }
}

impl Styled for Heatmap {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl RenderOnce for Heatmap {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = self.theme;
        let c = t.colors;
        let ty = t.typography;
        let max_val = self
            .max_value
            .unwrap_or_else(|| self.days.iter().map(|d| d.value).max().unwrap_or(1).max(1));

        let hovered_ix = window.use_keyed_state(
            ElementId::NamedChild(Box::new(self.id.clone()), SharedString::new_static("hover")),
            cx,
            |_, _| Option::<usize>::None,
        );
        let cur_hover = *hovered_ix.read(cx);
        let active_ix = cur_hover.or(self.selected).filter(|&i| i < self.days.len());

        let rows = self.rows;
        let cols = self.days.len().div_ceil(rows);
        let cell_sz = self.cell_size;
        let gap = self.cell_gap;
        let rad = self.radius;

        let mut week_cols = Vec::with_capacity(cols);
        for col in 0..cols {
            let mut cells = Vec::with_capacity(rows);
            for row in 0..rows {
                let ix = col * rows + row;
                if let Some(day) = self.days.get(ix) {
                    let level = heatmap_level(day.value, max_val);
                    let fill = heatmap_level_color(&t, self.palette, level);
                    let is_selected = self.selected == Some(ix);
                    let is_hovered = cur_hover == Some(ix);
                    let hov_state = hovered_ix.clone();
                    let on_sel = self.on_select.clone();
                    let cell_id =
                        ElementId::Name(SharedString::from(format!("{}-cell-{ix}", self.id)));

                    let mut cell = div()
                        .id(cell_id.clone())
                        .size(cell_sz)
                        .rounded(rad)
                        .bg(fill)
                        .cursor_pointer()
                        .when(is_selected || is_hovered, |d| {
                            d.border_1().border_color(t.focus_ring())
                        })
                        .on_hover(move |inside, _, cx| {
                            hov_state.update(cx, |slot, cx| {
                                let next = if *inside {
                                    Some(ix)
                                } else if *slot == Some(ix) {
                                    None
                                } else {
                                    *slot
                                };
                                if *slot != next {
                                    *slot = next;
                                    cx.notify();
                                }
                            });
                        })
                        .on_click(move |_, window, cx| {
                            if let Some(f) = &on_sel {
                                f(ix, window, cx);
                            }
                        });

                    if is_selected && self.focusable {
                        let h = focus::handle(window, cx, &cell_id);
                        cell = focus::wire(cell, Some(h), &cell_id, f32::from(rad), t.focus_ring());
                    }

                    cells.push(cell.into_any_element());
                } else {
                    cells.push(div().size(cell_sz).into_any_element());
                }
            }
            week_cols.push(div().flex().flex_col().gap(gap).children(cells));
        }

        let weekday_col = self.weekday_labels.then(|| {
            const DAYS: [&str; 7] = ["L", "M", "X", "J", "V", "S", "D"];
            div()
                .flex()
                .flex_col()
                .gap(gap)
                .pr(px(4.0))
                .children((0..rows).map(|r| {
                    let label = if rows == 7 { DAYS[r] } else { "" };
                    div()
                        .h(cell_sz)
                        .flex()
                        .items_center()
                        .text_size(px(10.0))
                        .text_color(c.muted)
                        .whitespace_nowrap()
                        .child(label)
                }))
        });

        let summary_bar = active_ix.map(|ix| {
            let day = &self.days[ix];
            div()
                .px(px(8.0))
                .py(px(3.0))
                .rounded(px(6.0))
                .bg(c.surface_2)
                .text_size(px(11.0))
                .text_color(c.text)
                .whitespace_nowrap()
                .child(format!("{} · {}", day.label, day.value))
        });

        let legend = self.show_legend.then(|| {
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(5.0))
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(c.muted)
                        .whitespace_nowrap()
                        .child(self.less_label),
                )
                .children((0..=4u8).map(|lvl| {
                    div()
                        .size(px(10.0))
                        .rounded(px(2.5))
                        .bg(heatmap_level_color(&t, self.palette, lvl))
                }))
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(c.muted)
                        .whitespace_nowrap()
                        .child(self.more_label),
                )
        });

        let footer = (summary_bar.is_some() || legend.is_some()).then(|| {
            div()
                .w_full()
                .pt(px(4.0))
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(div().children(summary_bar))
                .children(legend)
        });

        layout_probe::mark(
            self.base
                .id(self.id)
                .font_family(ty.ui_family)
                .p(px(12.0))
                .rounded(px(12.0))
                .bg(c.surface_1)
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_start()
                        .gap(gap)
                        .children(weekday_col)
                        .children(week_cols),
                )
                .children(footer)
                .child(div().hidden().font_weight(FontWeight::NORMAL)),
            BoxKind::Region,
            "heatmap",
            false,
        )
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Context, TestAppContext};
    use mk_theme::Theme;

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::motion::testing::{assert_idle, reduced_motion_override};
    use crate::testing::open_window;

    #[test]
    fn levels_and_colors_cover_all_five_buckets() {
        assert_eq!(heatmap_level(0, 16), 0);
        assert_eq!(heatmap_level(1, 16), 1);
        assert_eq!(heatmap_level(6, 16), 2);
        assert_eq!(heatmap_level(10, 16), 3);
        assert_eq!(heatmap_level(16, 16), 4);

        for theme in [Theme::light(), Theme::dark(), Theme::oled()] {
            let c0 = heatmap_level_color(&theme, HeatmapPalette::Accent, 0);
            let c4 = heatmap_level_color(&theme, HeatmapPalette::Accent, 4);
            assert_eq!(c0, theme.colors.surface_2);
            assert_eq!(c4, theme.colors.accent);
        }
    }

    struct HeatmapHarness;

    impl gpui::Render for HeatmapHarness {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            let theme = Theme::dark();
            let days = (0..35)
                .map(|i| HeatmapDay::new(format!("Día {}", i + 1), (i * 3) % 14))
                .collect();
            layout_probe::mark(
                div().size_full().p(px(12.0)).child(
                    Heatmap::new("hm-test", &theme, days)
                        .weekday_labels(true)
                        .selected(Some(10)),
                ),
                BoxKind::Region,
                "root",
                false,
            )
        }
    }

    #[gpui::test]
    fn heatmap_is_idle_and_passes_layout_audit(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let (_, vcx) = open_window(cx, |_, _| HeatmapHarness);
        assert_idle(vcx);
        let frame = measure(vcx, 560.0, 260.0);
        let mut bad = Vec::new();
        let at = |s: &str| s.to_string();
        check_texts(&at, &frame.texts, true, &mut bad);
        audit_scene(&at, &frame, "root", &["root"], &mut bad);
        assert!(bad.is_empty(), "layout issues: {bad:?}");
    }
}
