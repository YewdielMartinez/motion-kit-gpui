//! `SplitView`: two-pane split container built on [`Resizable`](crate::resizable::Resizable) with
//! a `20 px` `surface_1` frame, `outline_soft` border, and optional collapsible primary pane.
//!
//! ```ignore
//! SplitView::new("editor-split", &theme, 0.28)
//!     .min_ratio(0.18)
//!     .max_ratio(0.65)
//!     .collapsible(true)
//!     .collapsed(self.sidebar_collapsed)
//!     .first(sidebar)
//!     .second(editor)
//!     .on_change(|ratio, _, cx| { /* store ratio */ })
//!     .on_collapse(|shut, _, cx| { /* store collapsed */ })
//! ```

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, Div, ElementId, Empty, IntoElement, Pixels, RenderOnce, StyleRefinement,
    Styled, Window, div, prelude::*, px,
};
use mk_theme::Theme;

use crate::resizable::{Resizable, ResizablePane, SplitDirection};

type ChangeFn = Rc<dyn Fn(f32, &mut Window, &mut App) + 'static>;
type CollapseFn = Rc<dyn Fn(bool, &mut Window, &mut App) + 'static>;

const SPLIT_RADIUS: f32 = 20.0;
const DEFAULT_MIN_HEIGHT: f32 = 192.0;

/// Two-pane split view (`first` and `second`) over [`Resizable`].
#[derive(IntoElement)]
pub struct SplitView {
    id: ElementId,
    theme: Theme,
    ratio: f32,
    direction: SplitDirection,
    min_ratio: f32,
    max_ratio: f32,
    collapsible: bool,
    collapsed: bool,
    handle_size: Option<Pixels>,
    step_ratio: Option<f32>,
    collapse_duration: Option<Duration>,
    focusable: bool,
    handle_id: Option<ElementId>,
    first: AnyElement,
    second: AnyElement,
    on_change: Option<ChangeFn>,
    on_collapse: Option<CollapseFn>,
    base: Div,
}

impl SplitView {
    /// Creates a horizontal `SplitView` where the first pane takes `ratio` (`0.0..=1.0`).
    ///
    /// ```
    /// use mk_theme::Theme;
    /// use mk_ui::split_view::SplitView;
    ///
    /// let theme = Theme::dark();
    /// let _view = SplitView::new("main-split", &theme, 0.35)
    ///     .first("Sidebar")
    ///     .second("Content");
    /// ```
    pub fn new(id: impl Into<ElementId>, theme: &Theme, ratio: f32) -> Self {
        let c = theme.colors;
        let clean_ratio = if ratio.is_finite() {
            ratio.clamp(0.0, 1.0)
        } else {
            0.5
        };
        Self {
            id: id.into(),
            theme: *theme,
            ratio: clean_ratio,
            direction: SplitDirection::default(),
            min_ratio: 0.15,
            max_ratio: 0.85,
            collapsible: false,
            collapsed: false,
            handle_size: None,
            step_ratio: None,
            collapse_duration: None,
            focusable: true,
            handle_id: None,
            first: Empty.into_any_element(),
            second: Empty.into_any_element(),
            on_change: None,
            on_collapse: None,
            base: div()
                .w_full()
                .min_w(px(0.0))
                .min_h(px(DEFAULT_MIN_HEIGHT))
                .rounded(px(SPLIT_RADIUS))
                .bg(c.surface_1)
                .border_1()
                .border_color(c.outline_soft)
                .overflow_hidden(),
        }
    }

    /// Sets the split direction (`Horizontal` or `Vertical`).
    pub fn direction(mut self, direction: SplitDirection) -> Self {
        self.direction = direction;
        self
    }

    /// Minimum share (`0.0..=1.0`, default `0.15`) enforced for either pane.
    pub fn min_ratio(mut self, min: f32) -> Self {
        let clean = if min.is_finite() {
            min.clamp(0.0, 1.0)
        } else {
            0.15
        };
        self.min_ratio = clean;
        if self.max_ratio < clean {
            self.max_ratio = clean;
        }
        self
    }

    /// Maximum share (`0.0..=1.0`, default `0.85`) of the primary (`first`) pane.
    pub fn max_ratio(mut self, max: f32) -> Self {
        let clean = if max.is_finite() {
            max.clamp(self.min_ratio, 1.0)
        } else {
            0.85_f32.max(self.min_ratio)
        };
        self.max_ratio = clean;
        self
    }

    /// Whether the `first` pane can be collapsed via `Enter`, `Space`, or double-click.
    pub fn collapsible(mut self, collapsible: bool) -> Self {
        self.collapsible = collapsible;
        self
    }

    /// Whether the `first` pane is currently collapsed (`false` by default).
    pub fn collapsed(mut self, collapsed: bool) -> Self {
        self.collapsed = collapsed;
        self
    }

    /// Content of the first (left or top) pane.
    pub fn first(mut self, content: impl IntoElement) -> Self {
        self.first = content.into_any_element();
        self
    }

    /// Content of the second (right or bottom) pane.
    pub fn second(mut self, content: impl IntoElement) -> Self {
        self.second = content.into_any_element();
        self
    }

    /// Interactive hit thickness of the splitter handle (defaults to `Resizable`'s `8 px`).
    pub fn handle_size(mut self, size: Pixels) -> Self {
        self.handle_size = Some(size);
        self
    }

    /// Ratio step moved per keyboard arrow key press (defaults to `0.05`).
    pub fn step_ratio(mut self, step: f32) -> Self {
        self.step_ratio = Some(step);
        self
    }

    /// Duration of the collapse/expand animation on `ease::SHEET` (defaults to `320 ms`).
    pub fn collapse_duration(mut self, duration: Duration) -> Self {
        self.collapse_duration = Some(duration);
        self
    }

    /// Whether the splitter handle participates in keyboard `Tab` focus (default `true`).
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// Overrides the [`ElementId`] of the splitter handle.
    pub fn handle_id(mut self, id: impl Into<ElementId>) -> Self {
        self.handle_id = Some(id.into());
        self
    }

    /// Called with the updated `first` pane ratio when resized via pointer or keyboard.
    pub fn on_change(mut self, f: impl Fn(f32, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    /// Called when the collapsible `first` pane toggles between open and collapsed.
    pub fn on_collapse(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_collapse = Some(Rc::new(f));
        self
    }
}

impl Styled for SplitView {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl RenderOnce for SplitView {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let second_max = (1.0 - self.min_ratio).max(self.min_ratio);
        let mut inner = Resizable::new(self.id, &self.theme, vec![self.ratio, 1.0 - self.ratio])
            .direction(self.direction)
            .focusable(self.focusable)
            .size_full()
            .pane(
                ResizablePane::new(self.first)
                    .min_ratio(self.min_ratio)
                    .max_ratio(self.max_ratio)
                    .collapsible(self.collapsible)
                    .collapsed(self.collapsed),
            )
            .pane(
                ResizablePane::new(self.second)
                    .min_ratio(self.min_ratio)
                    .max_ratio(second_max),
            );

        if let Some(hs) = self.handle_size {
            inner = inner.handle_size(hs);
        }
        if let Some(step) = self.step_ratio {
            inner = inner.step_ratio(step);
        }
        if let Some(dur) = self.collapse_duration {
            inner = inner.collapse_duration(dur);
        }
        if let Some(hid) = self.handle_id {
            inner = inner.handle_id(0, hid);
        }
        if let Some(cb) = self.on_change {
            inner = inner.on_resize(move |ratios, window, cx| {
                if let Some(&r) = ratios.first() {
                    cb(r, window, cx);
                }
            });
        }
        if let Some(cb) = self.on_collapse {
            inner = inner.on_collapse(move |_, shut, window, cx| {
                cb(shut, window, cx);
            });
        }

        self.base.flex().child(inner)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{Context, Render, TestAppContext, Window, div, px};
    use mk_theme::Theme;

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::layout_probe::{BoxKind, mark};
    use crate::motion::testing::{assert_idle, freeze_clock, settle};
    use crate::testing;

    struct SplitHost {
        direction: SplitDirection,
        ratio: f32,
        collapsible: bool,
        collapsed: bool,
        last_ratio: Rc<Cell<f32>>,
        last_collapsed: Rc<Cell<bool>>,
    }

    impl Render for SplitHost {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let t = Theme::dark();
            let this_c = cx.entity();
            let this_col = cx.entity();
            let lr = self.last_ratio.clone();
            let lc = self.last_collapsed.clone();
            let root = div().w(px(560.0)).h(px(260.0)).p(px(16.0)).child(
                SplitView::new("sv-test", &t, self.ratio)
                    .direction(self.direction)
                    .h_full()
                    .min_ratio(0.20)
                    .max_ratio(0.80)
                    .collapsible(self.collapsible)
                    .collapsed(self.collapsed)
                    .first(div().p(px(10.0)).child("Barra lateral"))
                    .second(div().p(px(10.0)).child("Área principal"))
                    .on_change(move |r, _, cx| {
                        lr.set(r);
                        this_c.update(cx, |h, cx| {
                            h.ratio = r;
                            cx.notify();
                        });
                    })
                    .on_collapse(move |shut, _, cx| {
                        lc.set(shut);
                        this_col.update(cx, |h, cx| {
                            h.collapsed = shut;
                            cx.notify();
                        });
                    }),
            );
            mark(root, BoxKind::Region, "root", false)
        }
    }

    #[gpui::test]
    fn horizontal_split_keyboard_change_and_collapse(cx: &mut TestAppContext) {
        let _clock = freeze_clock();
        let last_ratio = Rc::new(Cell::new(0.35_f32));
        let last_collapsed = Rc::new(Cell::new(false));
        let (_h, vcx) = testing::open_window(cx, |_, _| SplitHost {
            direction: SplitDirection::Horizontal,
            ratio: 0.35,
            collapsible: true,
            collapsed: false,
            last_ratio: last_ratio.clone(),
            last_collapsed: last_collapsed.clone(),
        });
        assert_idle(vcx);

        testing::press(vcx, "tab right");
        assert!((last_ratio.get() - 0.40).abs() < 1e-5);

        testing::press(vcx, "home");
        assert!((last_ratio.get() - 0.20).abs() < 1e-5);

        testing::press(vcx, "enter");
        assert!(last_collapsed.get());
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn horizontal_split_layout_audit(cx: &mut TestAppContext) {
        let _clock = freeze_clock();
        let last_ratio = Rc::new(Cell::new(0.35_f32));
        let last_collapsed = Rc::new(Cell::new(false));
        let (_h, vcx) = testing::open_window(cx, |_, _| SplitHost {
            direction: SplitDirection::Horizontal,
            ratio: 0.35,
            collapsible: true,
            collapsed: false,
            last_ratio,
            last_collapsed,
        });

        let frame = measure(vcx, 560.0, 280.0);
        let mut bad = Vec::new();
        let at = |what: &str| what.to_string();
        check_texts(&at, &frame.texts, true, &mut bad);
        audit_scene(&at, &frame, "root", &["root"], &mut bad);
        assert!(bad.is_empty(), "layout audit failed: {bad:?}");
        assert_idle(vcx);
    }

    #[gpui::test]
    fn vertical_split_keyboard_and_layout_audit(cx: &mut TestAppContext) {
        let _clock = freeze_clock();
        let last_ratio = Rc::new(Cell::new(0.45_f32));
        let last_collapsed = Rc::new(Cell::new(false));
        let (_h, vcx) = testing::open_window(cx, |_, _| SplitHost {
            direction: SplitDirection::Vertical,
            ratio: 0.45,
            collapsible: false,
            collapsed: false,
            last_ratio: last_ratio.clone(),
            last_collapsed,
        });

        let frame = measure(vcx, 560.0, 280.0);
        let mut bad = Vec::new();
        let at = |what: &str| what.to_string();
        check_texts(&at, &frame.texts, true, &mut bad);
        audit_scene(&at, &frame, "root", &[], &mut bad);
        assert!(bad.is_empty(), "layout audit failed: {bad:?}");
        assert_idle(vcx);

        testing::press(vcx, "tab down");
        assert!((last_ratio.get() - 0.50).abs() < 1e-5);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn split_view_double_click_resets_to_initial_ratio_and_idles(cx: &mut TestAppContext) {
        let _clock = freeze_clock();
        let last_ratio = Rc::new(Cell::new(0.35_f32));
        let last_collapsed = Rc::new(Cell::new(false));
        let (_h, vcx) = testing::open_window(cx, |_, _| SplitHost {
            direction: SplitDirection::Horizontal,
            ratio: 0.35,
            collapsible: true,
            collapsed: false,
            last_ratio: last_ratio.clone(),
            last_collapsed,
        });
        assert_idle(vcx);

        // Move split via keyboard first.
        testing::press(vcx, "tab right right");
        assert!((last_ratio.get() - 0.45).abs() < 1e-5);

        // Double-click handle -> smoothly returns to initial 0.35 and settles idle.
        let hb = testing::bounds_of(vcx, "sv-test-handle-0").expect("split handle bounds");
        vcx.simulate_event(gpui::MouseDownEvent {
            button: gpui::MouseButton::Left,
            position: hb.center(),
            modifiers: gpui::Modifiers::none(),
            click_count: 2,
            first_mouse: false,
        });
        vcx.run_until_parked();
        assert!((last_ratio.get() - 0.35).abs() < 1e-5);
        settle(vcx);
        assert_idle(vcx);
    }
}
