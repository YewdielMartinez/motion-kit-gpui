//! Shared option list of MultiSelect / TagInput (`core/listbox.ts`).
//!
//! The web listbox is a panel under the field, as wide as it, with a gliding `accent_soft` pill
//! under the active option, matched letters marked, a checkbox that draws itself when an option is
//! chosen, optional group headings and an empty line. GPUI cannot blur, so the entrance is the
//! morph of the enclosing surface; the pill uses [`SlideIndicator`] (measured, 300 ms `SWATCH`).
//!
//! This module only lays the list out: the owner keeps the query, the active index, the chosen
//! values, the [`ScrollHandle`] and the [`SlideIndicator`], and supplies the click / hover callbacks.

use std::ops::Range;
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, App, ElementId, FontWeight, HighlightStyle, IntoElement, ParentElement,
    ScrollHandle, SharedString, Styled, StyledText, Window, div, point, prelude::*, px,
};
use mk_theme::Theme;

use crate::animated_check::AnimatedCheck;
use crate::command_palette::fuzzy_match;
use crate::motion::SlideIndicator;

/// Option row height (`min-height: 2.5rem`, `multi-select.css:242`).
pub(crate) const ROW_H: f32 = 40.0;
/// Space between rows (`gap: 2px`, `multi-select.css:221`).
pub(crate) const ROW_GAP: f32 = 2.0;
/// `--mk-listbox-padding: 0.35rem`.
pub(crate) const PANEL_PAD: f32 = 5.6;
/// `--mk-listbox-max-height: min(18rem, 50vh)`.
pub(crate) const PANEL_MAX_H: f32 = 288.0;
/// Group heading height (its web padding and 12 px label).
pub(crate) const GROUP_H: f32 = 26.0;
/// Option radius (`--mk-listbox-option-radius: 10px`).
pub(crate) const OPTION_RADIUS: f32 = 10.0;
/// Check box (`1.15rem`, `multi-select.css:280`).
const CHECK_SIZE: f32 = 18.4;

/// One row of the list.
#[derive(Clone, Debug)]
pub(crate) struct ComboRow {
    pub value: SharedString,
    pub label: SharedString,
    pub hint: Option<SharedString>,
    pub group: Option<SharedString>,
    /// Really unavailable (the row ignores the pointer and the keyboard).
    pub disabled: bool,
    /// Dimmed but still answers a click (an option past the `max`: the field shakes).
    pub dimmed: bool,
    pub checked: bool,
    /// When the check started drawing (zero frames once it lands).
    pub check_started: Option<Instant>,
}

pub(crate) type ComboPick = Rc<dyn Fn(usize, &mut Window, &mut App) + 'static>;
pub(crate) type ComboHover = Rc<dyn Fn(usize, &mut Window, &mut App) + 'static>;

/// Everything [`combo_panel`] needs for one frame.
pub(crate) struct ComboPanel<'a> {
    /// Prefix of every row's element id: `{id}-opt-{value}`.
    pub id: &'a str,
    pub theme: &'a Theme,
    pub width: f32,
    pub rows: &'a [ComboRow],
    pub query: &'a str,
    pub empty: &'a str,
    /// `multiselectable`: every row reserves (and draws) a checkbox.
    pub checkable: bool,
    pub indicator: &'a SlideIndicator,
    pub scroll: ScrollHandle,
    pub on_pick: Option<ComboPick>,
    pub on_hover: Option<ComboHover>,
}

/// Case- and accent-insensitive fold used by the filter (`normalize('NFD')` in the web, without
/// pulling a Unicode normalization crate: common Latin accents are mapped by hand).
pub(crate) fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|ch| match ch {
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            other => other,
        })
        .collect()
}

/// Byte ranges of the fuzzy match positions (merged, on `char` boundaries).
fn marked_ranges(text: &str, positions: &[usize]) -> Vec<Range<usize>> {
    let mut ranges: Vec<Range<usize>> = Vec::with_capacity(positions.len());
    for &pos in positions {
        let Some(ch) = text.get(pos..).and_then(|s| s.chars().next()) else {
            continue;
        };
        let end = pos + ch.len_utf8();
        if let Some(last) = ranges.last_mut() {
            if last.end == pos {
                last.end = end;
                continue;
            }
            if pos < last.end {
                continue;
            }
        }
        ranges.push(pos..end);
    }
    ranges
}

/// Window-space top of the row at `index`, inside the scrolled content (padding included).
pub(crate) fn row_top(rows: &[ComboRow], index: usize) -> f32 {
    let mut y = PANEL_PAD;
    let mut group: Option<&str> = None;
    for (ix, row) in rows.iter().enumerate() {
        if row.group.as_ref().map(|group| group.as_ref()) != group {
            group = row.group.as_ref().map(|group| group.as_ref());
            if group.is_some() {
                y += GROUP_H + ROW_GAP;
            }
        }
        if ix == index {
            return y;
        }
        y += ROW_H + ROW_GAP;
    }
    y
}

/// Scrolls the list the least needed to keep the active row in view (the web
/// `scrollIntoView({ block: 'nearest' })`).
pub(crate) fn reveal_active(scroll: &ScrollHandle, rows: &[ComboRow], active: Option<usize>) {
    let Some(index) = active else { return };
    let top = row_top(rows, index);
    let view_h = PANEL_MAX_H;
    let current = -f32::from(scroll.offset().y);
    let next = if top < current + PANEL_PAD {
        (top - PANEL_PAD).max(0.0)
    } else if top + ROW_H > current + view_h - PANEL_PAD {
        top + ROW_H - view_h + PANEL_PAD
    } else {
        current
    };
    if (next - current).abs() > 0.5 {
        scroll.set_offset(point(px(0.0), px(-next)));
    }
}

fn check_box(theme: &Theme, row: &ComboRow) -> AnyElement {
    let c = theme.colors;
    let mut box_el = div()
        .flex_none()
        .size(px(CHECK_SIZE))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(5.0));
    if row.checked {
        box_el = box_el.bg(c.accent);
        box_el = box_el.child(
            AnimatedCheck::new(c.on_accent.into())
                .size(px(12.0))
                .stroke_width(px(2.0))
                .animate_from(row.check_started),
        );
    } else {
        box_el = box_el.border(px(1.5)).border_color(c.outline);
    }
    box_el.into_any_element()
}

fn label_element(theme: &Theme, row: &ComboRow, query: &str) -> AnyElement {
    let c = theme.colors;
    let ty = theme.typography;
    let plain = |row: &ComboRow| {
        div()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .text_ellipsis()
            .whitespace_nowrap()
            .child(row.label.clone())
            .into_any_element()
    };
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return plain(row);
    }
    let Some(hit) = fuzzy_match(trimmed, &row.label) else {
        return plain(row);
    };
    let ranges = marked_ranges(&row.label, &hit.positions);
    if ranges.is_empty() {
        return plain(row);
    }
    let style = HighlightStyle {
        font_weight: Some(FontWeight::BOLD),
        underline: Some(gpui::UnderlineStyle {
            color: Some(c.accent.into()),
            thickness: px(2.0),
            wavy: false,
        }),
        ..Default::default()
    };
    let text = StyledText::new(row.label.clone())
        .with_highlights(ranges.into_iter().map(|range| (range, style)));
    div()
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .text_ellipsis()
        .whitespace_nowrap()
        .font_family(ty.ui_family)
        .child(text)
        .into_any_element()
}

/// Builds the list content (inside the morphing surface of the owner).
pub(crate) fn combo_panel(cfg: ComboPanel<'_>) -> AnyElement {
    let theme = cfg.theme;
    let c = theme.colors;
    let ty = theme.typography;

    let mut content = div()
        .id(ElementId::from(SharedString::from(format!(
            "{}-content",
            cfg.id
        ))))
        .relative()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(ROW_GAP))
        .p(px(PANEL_PAD))
        .font_family(ty.ui_family)
        .text_color(c.text)
        .text_size(px(15.0))
        .child(
            cfg.indicator
                .layer(theme.selected_fill(), px(OPTION_RADIUS)),
        );

    let mut group: Option<&str> = None;
    let mut children: Vec<AnyElement> = Vec::with_capacity(cfg.rows.len());
    for (ix, row) in cfg.rows.iter().enumerate() {
        if row.group.as_ref().map(|group| group.as_ref()) != group {
            group = row.group.as_ref().map(|group| group.as_ref());
            if let Some(title) = group {
                children.push(
                    div()
                        .h(px(GROUP_H))
                        .flex_none()
                        .px(px(12.0))
                        .flex()
                        .items_center()
                        .text_size(px(12.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c.muted)
                        .child(title.to_uppercase())
                        .into_any_element(),
                );
            }
        }

        let row_id = SharedString::from(format!("{}-opt-{}", cfg.id, row.value));
        let mut el = div()
            .id(ElementId::from(row_id.clone()))
            .debug_selector({
                let id = row_id.to_string();
                move || id
            })
            .relative()
            .w_full()
            .h(px(ROW_H))
            .flex_none()
            .px(px(12.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(9.6))
            .rounded(px(OPTION_RADIUS))
            .child(cfg.indicator.item(ix));

        if cfg.checkable {
            el = el.child(check_box(theme, row));
        }
        el = el.child(label_element(theme, row, cfg.query));
        if let Some(hint) = &row.hint {
            el = el.child(
                div()
                    .flex_none()
                    .max_w(px(140.0))
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .text_size(px(13.0))
                    .text_color(c.muted)
                    .child(hint.clone()),
            );
        }

        if row.dimmed || row.disabled {
            el = el
                .text_color(c.muted)
                .opacity(if row.disabled { 0.55 } else { 0.7 });
        }
        if row.disabled {
            el = el.cursor(gpui::CursorStyle::Arrow);
        } else if cfg.on_pick.is_some() {
            el = el.cursor_pointer();
            if let Some(pick) = &cfg.on_pick {
                let pick = pick.clone();
                el = el
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .on_click(move |_, window, cx| pick(ix, window, cx));
            }
        }
        if !row.disabled
            && let Some(hover) = &cfg.on_hover
        {
            let hover = hover.clone();
            el = el.on_hover(move |hovered, window, cx| {
                if *hovered {
                    hover(ix, window, cx);
                }
            });
        }
        children.push(el.into_any_element());
    }

    if cfg.rows.is_empty() {
        children.push(
            div()
                .w_full()
                .px(px(12.0))
                .py(px(12.0))
                .text_size(px(13.0))
                .text_color(c.muted)
                .text_center()
                .child(cfg.empty.to_string())
                .into_any_element(),
        );
    }

    content = content.children(children);
    div()
        .id(ElementId::from(SharedString::from(format!(
            "{}-list",
            cfg.id
        ))))
        .w(px(cfg.width))
        .max_h(px(PANEL_MAX_H))
        .overflow_y_scroll()
        .track_scroll(&cfg.scroll)
        .child(content)
        .into_any_element()
}
