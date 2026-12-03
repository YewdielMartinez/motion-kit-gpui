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
use std::time::{Duration, Instant};

use gpui::{
    App, Div, ElementId, FontWeight, IntoElement, ParentElement, Pixels, RenderOnce, SharedString,
    StyleRefinement, Styled, Window, div, prelude::*, px,
};
use mk_theme::{Rgba, Theme};

use crate::focus;
use crate::layout_probe::{self, BoxKind};
use crate::motion::{self, Enter, Stagger, elevation, enter_with};
use crate::scroll_area::{ScrollArea, ScrollAxis};

const READOUT_POP_DURATION: Duration = Duration::from_millis(220);
const MONTH_HEADER_HEIGHT: f32 = 14.0;
const MONTH_HEADER_GAP: f32 = 4.0;
const SCROLL_LANE_HEIGHT: f32 = 14.0;
const MIN_MONTH_LABEL_GAP: f32 = 28.0;

type DaySelectFn = Rc<dyn Fn(usize, &mut Window, &mut App) + 'static>;

/// One day cell inside a [`Heatmap`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeatmapDay {
    pub label: SharedString,
    pub value: u32,
    pub date: Option<SharedString>,
}

impl HeatmapDay {
    pub fn new(label: impl Into<SharedString>, value: u32) -> Self {
        Self {
            label: label.into(),
            value,
            date: None,
        }
    }

    /// Optional ISO date (`YYYY-MM-DD` or `YYYY-MM`) used to place month headers and enrich the
    /// readout card.
    pub fn date(mut self, date: impl Into<SharedString>) -> Self {
        self.date = Some(date.into());
        self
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

fn parse_year_month(raw: &str) -> Option<(&str, &str)> {
    let bytes = raw.as_bytes();
    if bytes.len() >= 7
        && bytes[4] == b'-'
        && bytes[..4].iter().all(u8::is_ascii_digit)
        && bytes[5..7].iter().all(u8::is_ascii_digit)
    {
        Some((&raw[..7], &raw[5..7]))
    } else {
        None
    }
}

fn month_abbrev(mm: &str) -> Option<&'static str> {
    match mm {
        "01" => Some("Ene"),
        "02" => Some("Feb"),
        "03" => Some("Mar"),
        "04" => Some("Abr"),
        "05" => Some("May"),
        "06" => Some("Jun"),
        "07" => Some("Jul"),
        "08" => Some("Ago"),
        "09" => Some("Sep"),
        "10" => Some("Oct"),
        "11" => Some("Nov"),
        "12" => Some("Dic"),
        _ => None,
    }
}

pub(crate) fn extract_month_headers(
    days: &[HeatmapDay],
    rows: usize,
    cols: usize,
    custom: &[SharedString],
    step: f32,
) -> Vec<(usize, SharedString)> {
    if cols == 0 || rows == 0 {
        return Vec::new();
    }
    let grid_w = cols as f32 * step;
    let mut out = Vec::new();
    let mut last_col: Option<usize> = None;
    let can_place = |col: usize, prev: Option<usize>| -> bool {
        let spaced = prev.is_none_or(|p| (col - p) as f32 * step >= MIN_MONTH_LABEL_GAP);
        let fits = (col as f32 * step + 26.0 <= grid_w) || cols <= 4;
        spaced && fits
    };

    if !custom.is_empty() {
        let mut last_lbl: Option<&str> = None;
        if custom.len() == cols {
            for (col, lbl) in custom.iter().enumerate() {
                let s = lbl.as_ref();
                if s.is_empty() || last_lbl == Some(s) {
                    continue;
                }
                last_lbl = Some(s);
                if can_place(col, last_col) {
                    out.push((col, lbl.clone()));
                    last_col = Some(col);
                }
            }
        } else {
            let count = custom.len();
            for (i, lbl) in custom.iter().enumerate() {
                let s = lbl.as_ref();
                if s.is_empty() || last_lbl == Some(s) {
                    continue;
                }
                let col = (i * cols) / count;
                last_lbl = Some(s);
                if can_place(col, last_col) {
                    out.push((col, lbl.clone()));
                    last_col = Some(col);
                }
            }
        }
        return out;
    }

    let mut last_ym: Option<&str> = None;
    for col in 0..cols {
        let found = (0..rows).find_map(|r| {
            let d = days.get(col * rows + r)?;
            d.date
                .as_ref()
                .and_then(|s| parse_year_month(s.as_ref()))
                .or_else(|| parse_year_month(d.label.as_ref()))
        });
        if let Some((ym, mm)) = found
            && last_ym != Some(ym)
        {
            last_ym = Some(ym);
            if let Some(name) = month_abbrev(mm)
                && can_place(col, last_col)
            {
                out.push((col, SharedString::new_static(name)));
                last_col = Some(col);
            }
        }
    }
    out
}

struct ReadoutAnimState {
    last_active: Option<usize>,
    pop_at: Option<Instant>,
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
    show_labels: bool,
    weekday_labels: Option<bool>,
    month_labels: Vec<SharedString>,
    scrollable: bool,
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
            show_labels: true,
            weekday_labels: None,
            month_labels: Vec::new(),
            scrollable: true,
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

    /// Shows or hides compact weekday (`L`, `M`, `V`) and month headers (`true` by default).
    pub fn show_labels(mut self, show: bool) -> Self {
        self.show_labels = show;
        self
    }

    pub fn weekday_labels(mut self, show: bool) -> Self {
        self.weekday_labels = Some(show);
        self
    }

    /// Optional explicit month headers placed above the week columns.
    pub fn month_labels<S: Into<SharedString>>(
        mut self,
        labels: impl IntoIterator<Item = S>,
    ) -> Self {
        self.month_labels = labels.into_iter().map(Into::into).collect();
        self
    }

    /// Wraps the week grid in a horizontal [`ScrollArea`] (`true` by default).
    pub fn scrollable(mut self, scrollable: bool) -> Self {
        self.scrollable = scrollable;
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
        let at = motion::now();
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

        let readout_state = window.use_keyed_state(
            ElementId::NamedChild(
                Box::new(self.id.clone()),
                SharedString::new_static("readout-anim"),
            ),
            cx,
            |_, _| ReadoutAnimState {
                last_active: active_ix,
                pop_at: None,
            },
        );
        let readout_pop_at = readout_state.update(cx, |st, _| {
            if st.last_active != active_ix {
                st.last_active = active_ix;
                st.pop_at = if active_ix.is_some() && !motion::reduced_motion() {
                    Some(at)
                } else {
                    None
                };
            }
            if let Some(start) = st.pop_at
                && motion::progress(start, READOUT_POP_DURATION, at) >= 1.0
            {
                st.pop_at = None;
            }
            st.pop_at
        });

        let rows = self.rows;
        let cols = self.days.len().div_ceil(rows);
        let cell_sz = self.cell_size;
        let gap = self.cell_gap;
        let rad = self.radius;
        let step = f32::from(cell_sz) + f32::from(gap);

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
            week_cols.push(div().flex().flex_col().flex_none().gap(gap).children(cells));
        }

        let month_headers = if self.show_labels {
            extract_month_headers(&self.days, rows, cols, &self.month_labels, step)
        } else {
            Vec::new()
        };
        let has_months = !month_headers.is_empty();
        let month_offset = if has_months {
            MONTH_HEADER_HEIGHT + MONTH_HEADER_GAP
        } else {
            0.0
        };

        let show_weekdays = self.weekday_labels.unwrap_or(self.show_labels);
        let weekday_col = show_weekdays.then(|| {
            div()
                .flex()
                .flex_col()
                .flex_none()
                .gap(gap)
                .pr(px(4.0))
                .pt(px(month_offset))
                .children((0..rows).map(|r| {
                    let lbl = match (rows, r) {
                        (7, 0) | (_, 0) => Some("L"),
                        (7, 2) => Some("M"),
                        (7, 4) => Some("V"),
                        _ => None,
                    };
                    div()
                        .h(cell_sz)
                        .flex()
                        .items_center()
                        .when_some(lbl, |d, text| {
                            d.child(
                                div()
                                    .text_size(px(10.0))
                                    .line_height(px(12.0))
                                    .text_color(c.muted)
                                    .whitespace_nowrap()
                                    .child(text),
                            )
                        })
                }))
        });

        let grid_w = (cols as f32 * f32::from(cell_sz)
            + cols.saturating_sub(1) as f32 * f32::from(gap))
        .max(f32::from(cell_sz));
        let grid_h = (rows as f32 * f32::from(cell_sz)
            + rows.saturating_sub(1) as f32 * f32::from(gap))
        .max(f32::from(cell_sz));

        let month_row = has_months.then(|| {
            div()
                .relative()
                .w(px(grid_w))
                .h(px(MONTH_HEADER_HEIGHT))
                .flex_none()
                .children(month_headers.into_iter().map(|(col, lbl)| {
                    div()
                        .absolute()
                        .top_0()
                        .left(px(col as f32 * step))
                        .text_size(px(10.0))
                        .line_height(px(MONTH_HEADER_HEIGHT))
                        .text_color(c.muted)
                        .whitespace_nowrap()
                        .child(lbl)
                }))
        });

        let weeks_block = div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(MONTH_HEADER_GAP))
            .children(month_row)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_start()
                    .gap(gap)
                    .children(week_cols),
            );

        let grid_region = if self.scrollable {
            let scroll_h = month_offset + grid_h + SCROLL_LANE_HEIGHT;
            ScrollArea::new(
                ElementId::NamedChild(
                    Box::new(self.id.clone()),
                    SharedString::new_static("scroll"),
                ),
                &t,
            )
            .axis(ScrollAxis::Horizontal)
            .fade_edges(true)
            .fade_color(c.surface_1)
            .flex_1()
            .min_w_0()
            .h(px(scroll_h))
            .child(weeks_block.pb(px(SCROLL_LANE_HEIGHT)))
            .into_any_element()
        } else {
            weeks_block.into_any_element()
        };

        let summary_bar = active_ix.map(|ix| {
            let day = &self.days[ix];
            let level = heatmap_level(day.value, max_val);
            let swatch = heatmap_level_color(&t, self.palette, level);
            let date_text: SharedString = match &day.date {
                Some(d) if d.as_ref() != day.label.as_ref() && !day.label.is_empty() => {
                    SharedString::from(format!("{d} · {}", day.label))
                }
                Some(d) => d.clone(),
                None => day.label.clone(),
            };
            let card = div()
                .px(px(10.0))
                .py(px(5.0))
                .rounded(px(8.0))
                .bg(c.surface_3)
                .border_1()
                .border_color(c.outline_soft)
                .shadow(elevation::shadow(&t))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(div().size(px(8.0)).rounded(px(2.0)).flex_none().bg(swatch))
                .child(
                    div()
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(c.text)
                        .whitespace_nowrap()
                        .child(date_text),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(c.text)
                        .whitespace_nowrap()
                        .child(format!("{}", day.value)),
                );
            enter_with(
                card,
                Enter::Pop,
                None,
                0,
                Stagger::new(READOUT_POP_DURATION, Duration::ZERO, Duration::ZERO),
                readout_pop_at,
            )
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
                .child(layout_probe::mark(
                    div()
                        .w_full()
                        .flex()
                        .flex_row()
                        .items_start()
                        .gap(gap)
                        .children(weekday_col)
                        .child(grid_region),
                    BoxKind::Widget,
                    "heatmap-grid",
                    false,
                ))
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
    use crate::motion::testing::{
        FrameProbe, assert_idle, freeze_clock, reduced_motion_override, render_frame, settle,
    };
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

    #[test]
    fn month_headers_extract_from_dates_and_custom_labels() {
        let days: Vec<HeatmapDay> = (0..70)
            .map(|i| {
                let month = if i < 28 {
                    "2026-01"
                } else if i < 56 {
                    "2026-02"
                } else {
                    "2026-03"
                };
                HeatmapDay::new(format!("Día {}", i + 1), i as u32)
                    .date(format!("{month}-{:02}", (i % 28) + 1))
            })
            .collect();
        let headers = extract_month_headers(&days, 7, 10, &[], 15.0);
        assert_eq!(
            headers,
            vec![
                (0, SharedString::new_static("Ene")),
                (4, SharedString::new_static("Feb")),
                (8, SharedString::new_static("Mar")),
            ]
        );

        let custom = [
            SharedString::new_static("Q1"),
            SharedString::new_static("Q2"),
        ];
        let custom_headers = extract_month_headers(&days, 7, 10, &custom, 15.0);
        assert_eq!(
            custom_headers,
            vec![
                (0, SharedString::new_static("Q1")),
                (5, SharedString::new_static("Q2")),
            ]
        );
    }

    struct HeatmapHarness {
        weeks: usize,
        selected: Option<usize>,
        show_labels: bool,
        scrollable: bool,
    }

    impl gpui::Render for HeatmapHarness {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            let theme = Theme::dark();
            let days = (0..(self.weeks * 7))
                .map(|i| {
                    let m = (i / 28) % 12 + 1;
                    let d = (i % 28) + 1;
                    HeatmapDay::new(format!("Día {}", i + 1), ((i * 3) % 14) as u32)
                        .date(format!("2026-{m:02}-{d:02}"))
                })
                .collect();
            layout_probe::mark(
                div().size_full().p(px(12.0)).child(
                    Heatmap::new("hm-test", &theme, days)
                        .show_labels(self.show_labels)
                        .scrollable(self.scrollable)
                        .selected(self.selected),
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
        let (_, vcx) = open_window(cx, |_, _| HeatmapHarness {
            weeks: 5,
            selected: Some(10),
            show_labels: true,
            scrollable: true,
        });
        assert_idle(vcx);
        let frame = measure(vcx, 560.0, 260.0);
        let mut bad = Vec::new();
        let at = |s: &str| s.to_string();
        check_texts(&at, &frame.texts, true, &mut bad);
        audit_scene(&at, &frame, "root", &["root"], &mut bad);
        assert!(bad.is_empty(), "layout issues: {bad:?}");
    }

    #[gpui::test]
    fn heatmap_52_weeks_scrolls_horizontally_and_passes_audit(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let (_, vcx) = open_window(cx, |_, _| HeatmapHarness {
            weeks: 52,
            selected: Some(120),
            show_labels: true,
            scrollable: true,
        });
        assert_idle(vcx);

        // At 920 px the full 52-week grid fits comfortably and passes strict layout audit.
        let frame_wide = measure(vcx, 920.0, 280.0);
        let mut bad = Vec::new();
        let at = |s: &str| s.to_string();
        check_texts(&at, &frame_wide.texts, true, &mut bad);
        audit_scene(&at, &frame_wide, "root", &["root"], &mut bad);
        assert!(bad.is_empty(), "wide layout issues: {bad:?}");

        // At 480 px it stays idle and texts stay single-row without wrapping.
        let frame_narrow = measure(vcx, 480.0, 280.0);
        let mut bad_texts = Vec::new();
        check_texts(&at, &frame_narrow.texts, true, &mut bad_texts);
        assert!(bad_texts.is_empty(), "narrow text issues: {bad_texts:?}");
        assert_idle(vcx);
    }

    #[gpui::test]
    fn heatmap_readout_pop_on_selection_change_settles_and_honors_reduced_motion(
        cx: &mut TestAppContext,
    ) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open_window(cx, |_, _| HeatmapHarness {
            weeks: 8,
            selected: Some(4),
            show_labels: true,
            scrollable: true,
        });
        assert_idle(vcx);

        view.update(vcx, |h, cx| {
            h.selected = Some(24);
            cx.notify();
        });
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(
            probe.requested() > 0,
            "selection change should trigger 220 ms Enter::Pop on readout card"
        );
        settle(vcx);
        assert_idle(vcx);

        let _r2 = reduced_motion_override(true);
        view.update(vcx, |h, cx| {
            h.selected = Some(30);
            cx.notify();
        });
        assert_idle(vcx);
    }
}
