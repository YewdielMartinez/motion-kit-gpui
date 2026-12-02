//! `CodeBlock`: source-code block rendered exclusively in `Geist Mono`
//! (`theme.typography.mono_family`) with optional line numbers, highlighted lines, syntax
//! highlights, optional [`ScrollArea`](crate::scroll_area::ScrollArea) height limit, and one-click
//! [`CopyButton`](crate::copy_button::CopyButton) feedback.
//!
//! ```ignore
//! CodeBlock::new("snippet", &theme, "fn main() {\n    println!(\"hola\");\n}")
//!     .title("main.rs")
//!     .lang("Rust")
//!     .highlight_lines([2])
//! ```

use std::collections::HashSet;
use std::ops::Range;
use std::time::Instant;

use gpui::{
    App, Div, ElementId, FontWeight, HighlightStyle, IntoElement, ParentElement, Pixels,
    RenderOnce, SharedString, StyleRefinement, Styled, StyledText, Window, div, prelude::*, px,
};
use mk_theme::Theme;

use crate::copy_button::{CopyButton, CopyFeedback};
use crate::layout_probe::{self, BoxKind};
use crate::scroll_area::{ScrollArea, ScrollAxis};

/// Source-code block with `Geist Mono` typography, line numbers, highlighted lines, and copy.
#[derive(IntoElement)]
pub struct CodeBlock {
    base: Div,
    id: ElementId,
    theme: Theme,
    code: SharedString,
    title: Option<SharedString>,
    lang: Option<SharedString>,
    line_numbers: bool,
    start_line: usize,
    highlight_lines: HashSet<usize>,
    highlights: Vec<(Range<usize>, HighlightStyle)>,
    copyable: bool,
    copy_id: Option<ElementId>,
    copied_override: Option<bool>,
    copied_at_override: Option<Instant>,
    max_height: Option<Pixels>,
    wrap: bool,
}

impl CodeBlock {
    pub fn new(id: impl Into<ElementId>, theme: &Theme, code: impl Into<SharedString>) -> Self {
        Self {
            base: div().flex().flex_col().min_w_0(),
            id: id.into(),
            theme: *theme,
            code: code.into(),
            title: None,
            lang: None,
            line_numbers: true,
            start_line: 1,
            highlight_lines: HashSet::new(),
            highlights: Vec::new(),
            copyable: true,
            copy_id: None,
            copied_override: None,
            copied_at_override: None,
            max_height: None,
            wrap: false,
        }
    }

    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn lang(mut self, lang: impl Into<SharedString>) -> Self {
        self.lang = Some(lang.into());
        self
    }

    pub fn line_numbers(mut self, show: bool) -> Self {
        self.line_numbers = show;
        self
    }

    pub fn start_line(mut self, start: usize) -> Self {
        self.start_line = start.max(1);
        self
    }

    /// Highlights the given 1-based line numbers (matching the displayed gutter numbers).
    pub fn highlight_lines(mut self, lines: impl IntoIterator<Item = usize>) -> Self {
        self.highlight_lines = lines.into_iter().collect();
        self
    }

    /// Global UTF-8 byte ranges in `code` to style with syntax [`HighlightStyle`]s.
    pub fn highlights(mut self, highlights: Vec<(Range<usize>, HighlightStyle)>) -> Self {
        self.highlights = highlights;
        self
    }

    pub fn copyable(mut self, copyable: bool) -> Self {
        self.copyable = copyable;
        self
    }

    pub fn copy_id(mut self, id: impl Into<ElementId>) -> Self {
        self.copy_id = Some(id.into());
        self
    }

    pub fn copied(mut self, copied: bool) -> Self {
        self.copied_override = Some(copied);
        self
    }

    pub fn copied_at(mut self, at: Option<Instant>) -> Self {
        self.copied_at_override = at;
        self
    }

    pub fn max_height(mut self, max_h: Pixels) -> Self {
        self.max_height = Some(max_h);
        self
    }

    pub fn wrap(mut self, wrap: bool) -> Self {
        self.wrap = wrap;
        self
    }
}

impl Styled for CodeBlock {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

/// Slices global `highlights` into valid UTF-8 byte ranges relative to a single line `[line_start..line_end]`.
pub(crate) fn slice_line_highlights(
    line: &str,
    line_start: usize,
    highlights: &[(Range<usize>, HighlightStyle)],
) -> Vec<(Range<usize>, HighlightStyle)> {
    let line_end = line_start + line.len();
    let mut out = Vec::new();
    for (range, style) in highlights {
        if range.end <= line_start || range.start >= line_end {
            continue;
        }
        let s = range.start.saturating_sub(line_start);
        let e = (range.end - line_start).min(line.len());
        if s < e && line.is_char_boundary(s) && line.is_char_boundary(e) {
            out.push((s..e, *style));
        }
    }
    out
}

impl RenderOnce for CodeBlock {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = self.theme;
        let c = t.colors;
        let ty = t.typography;

        let copy_state = window.use_keyed_state(
            ElementId::NamedChild(Box::new(self.id.clone()), SharedString::new_static("copy")),
            cx,
            |_, _| CopyFeedback::default(),
        );

        let show_header = self.title.is_some() || self.lang.is_some() || self.copyable;
        let copied_at = self.copied_at_override.or(copy_state.read(cx).copied_at);
        let copy_entity = copy_state;
        let copy_btn_id = self.copy_id.unwrap_or_else(|| {
            ElementId::NamedChild(
                Box::new(self.id.clone()),
                SharedString::new_static("copy-btn"),
            )
        });

        let header = show_header.then(|| {
            let mut copy_btn = CopyButton::new(copy_btn_id, &t, self.code.clone())
                .copied_at(copied_at)
                .on_copy(move |_, cx| {
                    copy_entity.update(cx, |fb, cx| {
                        fb.schedule_revert(cx);
                    });
                });
            if let Some(forced) = self.copied_override {
                copy_btn = copy_btn.copied(forced);
            }

            div()
                .w_full()
                .px(px(12.0))
                .py(px(8.0))
                .bg(c.surface_2)
                .font_family(ty.ui_family)
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .min_w_0()
                        .when_some(self.title.clone(), |d, title| {
                            d.child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(c.text)
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .child(title),
                            )
                        })
                        .when_some(self.lang.clone(), |d, lang| {
                            d.child(
                                div()
                                    .px(px(6.0))
                                    .py(px(1.0))
                                    .rounded(px(6.0))
                                    .bg(c.surface_3)
                                    .text_size(px(11.0))
                                    .text_color(c.muted)
                                    .whitespace_nowrap()
                                    .child(lang),
                            )
                        }),
                )
                .when(self.copyable, |d| {
                    d.child(div().flex_none().child(copy_btn))
                })
        });

        let raw = self.code.as_ref();
        let line_count = raw.lines().count().max(1);
        let max_num = self.start_line + line_count - 1;
        let gutter_digits = max_num.to_string().len().max(2);
        let gutter_w = px(gutter_digits as f32 * 8.5 + 10.0);

        let mut offset = 0usize;
        let mut line_rows = Vec::new();
        for (ix, line_str) in raw.split('\n').enumerate() {
            let clean = line_str.strip_suffix('\r').unwrap_or(line_str);
            let line_num = self.start_line + ix;
            let is_hl = self.highlight_lines.contains(&line_num);
            let line_hls = slice_line_highlights(clean, offset, &self.highlights);
            offset += line_str.len() + 1;

            let text_el = if line_hls.is_empty() {
                let txt = SharedString::from(if clean.is_empty() {
                    " ".to_string()
                } else {
                    clean.to_string()
                });
                div()
                    .when(!self.wrap, |d| d.whitespace_nowrap())
                    .child(txt)
                    .into_any_element()
            } else {
                StyledText::new(SharedString::from(clean.to_string()))
                    .with_highlights(line_hls)
                    .into_any_element()
            };

            let row_bg = if is_hl {
                let sf = t.selected_fill();
                gpui::Rgba {
                    a: sf.a * 0.45,
                    ..sf
                }
            } else {
                gpui::Rgba {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: 0.0,
                }
            };

            let mut row = div()
                .w_full()
                .px(px(12.0))
                .py(px(1.5))
                .bg(row_bg)
                .flex()
                .flex_row()
                .items_start()
                .gap(px(12.0))
                .relative();

            if is_hl {
                row = row.child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .bottom_0()
                        .w(px(2.0))
                        .bg(c.accent),
                );
            }
            if self.line_numbers {
                row = row.child(
                    div()
                        .w(gutter_w)
                        .flex_none()
                        .text_right()
                        .text_color(if is_hl { c.text } else { c.muted })
                        .whitespace_nowrap()
                        .child(line_num.to_string()),
                );
            }
            row = row.child(div().flex_1().min_w_0().text_color(c.text).child(text_el));
            line_rows.push(row);
        }

        let lines_col = div()
            .w_full()
            .py(px(10.0))
            .font_family(ty.mono_family)
            .text_size(px(ty.mono_size))
            .line_height(px(ty.mono_size * 1.55))
            .flex()
            .flex_col()
            .children(line_rows);

        let body = if let Some(max_h) = self.max_height {
            ScrollArea::new(
                ElementId::NamedChild(
                    Box::new(self.id.clone()),
                    SharedString::new_static("scroll"),
                ),
                &t,
            )
            .axis(if self.wrap {
                ScrollAxis::Vertical
            } else {
                ScrollAxis::Both
            })
            .fade_edges(true)
            .fade_color(c.surface_1)
            .h(max_h)
            .w_full()
            .child(lines_col)
            .into_any_element()
        } else {
            lines_col.into_any_element()
        };

        layout_probe::mark(
            self.base
                .id(self.id)
                .rounded(px(12.0))
                .bg(c.surface_1)
                .border_1()
                .border_color(c.outline_soft)
                .overflow_hidden()
                .children(header)
                .child(body),
            BoxKind::Region,
            "code_block",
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
    fn slice_line_highlights_maps_utf8_offsets_per_line() {
        let code = "let ñ = 1;\nlet x = 42;";
        let hl = HighlightStyle {
            font_weight: Some(FontWeight::BOLD),
            ..Default::default()
        };
        let pos_42 = code.find("42").unwrap();
        let ranges = vec![(pos_42..pos_42 + 2, hl)];
        let l0 = slice_line_highlights("let ñ = 1;", 0, &ranges);
        assert!(l0.is_empty());
        let l1 = slice_line_highlights("let x = 42;", 12, &ranges);
        assert_eq!(l1.len(), 1);
        assert_eq!(l1[0].0, 8..10);
    }

    struct CodeHarness;

    impl gpui::Render for CodeHarness {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            let theme = Theme::dark();
            layout_probe::mark(
                div().size_full().p(px(12.0)).child(
                    CodeBlock::new(
                        "cb-test",
                        &theme,
                        "fn greet(name: &str) {\n    println!(\"hola {name}\");\n}",
                    )
                    .title("main.rs")
                    .lang("Rust")
                    .highlight_lines([2])
                    .max_height(px(160.0)),
                ),
                BoxKind::Region,
                "root",
                false,
            )
        }
    }

    #[gpui::test]
    fn code_block_is_idle_and_passes_layout_audit(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let (_, vcx) = open_window(cx, |_, _| CodeHarness);
        assert_idle(vcx);
        let frame = measure(vcx, 560.0, 260.0);
        let mut bad = Vec::new();
        let at = |s: &str| s.to_string();
        check_texts(&at, &frame.texts, true, &mut bad);
        audit_scene(&at, &frame, "root", &["root"], &mut bad);
        assert!(bad.is_empty(), "layout issues: {bad:?}");
    }
}
