//! `SegmentedControl` and `Segment`: a row of mutually exclusive options on a tonal track.
//!
//! Stateless: the caller owns the value and re-renders from the `on_change` callback.
//! The selected capsule (`Theme::selected_fill()` / `Theme::on_selected()`) slides smoothly across
//! options via [`SlideIndicator`] (`SWATCH` over 450 ms, 0 frames at rest, snaps under reduced
//! motion). Every enabled segment is a `Tab` stop (`Enter` / `Space` select) and `Left` / `Right`
//! arrow keys move focus and selection between segments.

use std::rc::Rc;

use gpui::{
    App, ElementId, IntoElement, MouseButton, RenderOnce, Rgba, SharedString, Window, actions,
    canvas, div, prelude::*, px,
};
use mk_theme::{Radius, Theme};

use crate::button::{is_squashing, press_state};
use crate::focus;
use crate::motion::{
    self, DISABLED_OPACITY, IndicatorMotion, Interaction, SlideIndicator, state_layer,
};
use mk_icons::{Icon, icon};

type IndexFn = Rc<dyn Fn(usize, &mut Window, &mut App) + 'static>;

/// Key context of a [`SegmentedControl`] segment.
pub(crate) const CONTEXT: &str = "MkSegmented";

actions!(
    mk_segmented,
    [
        /// Focus and select the previous segment (`Left`).
        SegPrev,
        /// Focus and select the next segment (`Right`).
        SegNext,
    ]
);

struct SegmentedKeysReady;
impl gpui::Global for SegmentedKeysReady {}

/// Binds `Left` / `Right` arrow navigation for [`SegmentedControl`] (idempotent; called by
/// [`crate::init`] and lazily on first render).
pub(crate) fn bind_keys(cx: &mut App) {
    if cx.has_global::<SegmentedKeysReady>() {
        return;
    }
    cx.set_global(SegmentedKeysReady);
    let c = Some(CONTEXT);
    cx.bind_keys([
        gpui::KeyBinding::new("left", SegPrev, c),
        gpui::KeyBinding::new("right", SegNext, c),
    ]);
}

/// One option of a [`SegmentedControl`].
#[derive(Clone, Debug)]
pub struct Segment {
    pub label: SharedString,
    pub icon: Option<Icon>,
}

impl Segment {
    /// Creates a segment with a text label.
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            icon: None,
        }
    }

    /// Adds a leading 16 px icon to the segment.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }
}

/// A row of mutually exclusive options on a tonal capsule track (System / Dark / Light in Settings).
/// The selected segment is highlighted by a sliding [`SlideIndicator`] in
/// [`Theme::selected_fill`] with [`Theme::on_selected`] text; unselected segments are muted text
/// with a Material hover/press [`state_layer`].
///
/// ```ignore
/// SegmentedControl::new("theme", &theme, ["Sistema", "Oscuro", "Claro"])
///     .selected(1)
///     .on_change(|ix, _, cx| { /* store ix */ })
/// ```
#[derive(IntoElement)]
pub struct SegmentedControl {
    id: SharedString,
    theme: Theme,
    segments: Vec<Segment>,
    selected: usize,
    track: Option<Rgba>,
    disabled: bool,
    focusable: bool,
    compact: bool,
    on_change: Option<IndexFn>,
}

impl SegmentedControl {
    /// Creates a segmented control with `segments` and `selected = 0`.
    pub fn new<S: Into<Segment>>(
        id: impl Into<SharedString>,
        theme: &Theme,
        segments: impl IntoIterator<Item = S>,
    ) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            segments: segments.into_iter().map(Into::into).collect(),
            selected: 0,
            track: None,
            disabled: false,
            focusable: true,
            compact: false,
            on_change: None,
        }
    }

    /// Tighter segments (6 px of horizontal padding instead of 14 px): for a control that has to
    /// fit a narrow panel next to other things.
    pub fn compact(mut self, compact: bool) -> Self {
        self.compact = compact;
        self
    }

    /// Dimmed (`DISABLED_OPACITY` = 0.38), inert and not focusable.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Keyboard focus: every segment is a tab stop (`Enter` / `Space` select it, `Left` / `Right`
    /// move focus and selection) and shows the ring. On by default; `false` for decorative use.
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// Index of the selected segment.
    pub fn selected(mut self, ix: usize) -> Self {
        self.selected = ix;
        self
    }

    /// Track color; defaults to `surface_2` (equivalent to web `--mk-surface-3`).
    pub fn track(mut self, track: Rgba) -> Self {
        self.track = Some(track);
        self
    }

    /// Callback invoked with the clicked/activated segment index.
    pub fn on_change(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }
}

impl From<&str> for Segment {
    fn from(label: &str) -> Self {
        Segment::new(label.to_string())
    }
}

impl From<String> for Segment {
    fn from(label: String) -> Self {
        Segment::new(label)
    }
}

impl From<SharedString> for Segment {
    fn from(label: SharedString) -> Self {
        Segment::new(label)
    }
}

impl RenderOnce for SegmentedControl {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        crate::ensure_init(cx);
        bind_keys(cx);
        let c = self.theme.colors;
        let ty = self.theme.typography;
        let track = self.track.unwrap_or(c.surface_2);
        let selected_bg = self.theme.selected_fill();
        let selected_fg = self.theme.on_selected();
        let hover_bg = state_layer(c.text, track, Interaction::Hover);
        let press_bg = state_layer(c.text, track, Interaction::Press);

        let on_change = self.on_change;
        let id = self.id;
        let enabled = !self.disabled;
        let interactive = enabled && on_change.is_some();
        let focusable = self.focusable && interactive;
        let pad = if self.compact { 6.0 } else { 14.0 };
        let text_size = if self.compact {
            ty.ui_size_sm
        } else {
            ty.ui_size_md
        };

        let indicator_key = ElementId::NamedChild(
            Box::new(ElementId::from(id.clone())),
            SharedString::new_static("slide-indicator"),
        );
        let indicator = window
            .use_keyed_state(indicator_key, cx, |_, _| {
                SlideIndicator::with_motion(IndicatorMotion::SWATCH)
            })
            .read(cx)
            .clone();

        let len = self.segments.len();
        indicator.truncate_items(len);
        indicator.select((self.selected < len).then_some(self.selected));

        let items: Vec<_> = self
            .segments
            .into_iter()
            .enumerate()
            .map(|(ix, seg)| {
                let selected = ix == self.selected;
                let fg = if selected { selected_fg } else { c.muted };
                let on_change_click = on_change.clone();
                let seg_id = ElementId::NamedInteger(id.clone(), ix as u64);
                let focus = focusable.then(|| focus::handle(window, cx, &seg_id));
                let ps_entity = press_state(window, cx, &seg_id);
                let ps_val = *ps_entity.read(cx);
                let squashing = is_squashing(ps_val, interactive);

                let inner_id = ElementId::NamedChild(Box::new(seg_id.clone()), "seg-inner".into());
                let inner = div()
                    .id(inner_id)
                    .when(squashing.is_some(), |d| d.size_full())
                    .when(squashing.is_none(), |d| {
                        d.h(px(28.0)).flex_shrink().min_w(px(0.0))
                    })
                    .px(px(pad))
                    // A segment is as wide as its label and the label never wraps; in a row that is
                    // too narrow the segments shrink together and cut their label with an ellipsis.
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_center()
                    .gap(px(6.0))
                    .rounded_full()
                    .text_color(fg)
                    .when(interactive && !selected, |d| {
                        d.hover(move |s| s.bg(hover_bg).text_color(c.text))
                            .active(move |s| s.bg(press_bg))
                    })
                    .when_some(seg.icon, |d, i| d.child(icon(i, 16.0, fg)))
                    .child(
                        div()
                            .min_w(px(0.0))
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .child(seg.label),
                    );

                let body = if let Some(sz) = squashing {
                    motion::press_squash(inner, sz, ps_val.pressed_at).into_any_element()
                } else {
                    inner.into_any_element()
                };

                let ps_down = ps_entity.clone();
                let mut el = div()
                    .id(seg_id.clone())
                    .relative()
                    .occlude()
                    .h(px(28.0))
                    .flex()
                    .flex_shrink()
                    .min_w(px(0.0))
                    .rounded_full()
                    .child(indicator.item(ix))
                    .child(body)
                    .when(interactive, |d| {
                        d.cursor_pointer()
                            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                ps_down.update(cx, |s, _| s.pressed_at = Some(motion::now()));
                                window.refresh();
                            })
                    });

                if squashing.is_none() {
                    let ps_measure = ps_entity;
                    el = el.child(
                        canvas(
                            move |bounds, _, cx| {
                                ps_measure.update(cx, |s, _| s.last_size = Some(bounds.size));
                            },
                            |_, (), _, _| {},
                        )
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full(),
                    );
                    if interactive
                        && !motion::reduced_motion()
                        && motion::squash_running(ps_val.pressed_at, motion::now())
                    {
                        motion::request_frame(window);
                    }
                }
                if interactive && let Some(f) = on_change_click {
                    el = el.on_click(move |_, window, cx| f(ix, window, cx));
                }
                if focusable {
                    el = el.key_context(CONTEXT);
                    if len > 1 {
                        let prev_ix = (ix + len - 1) % len;
                        let next_ix = (ix + 1) % len;
                        let prev_h = focus::handle(
                            window,
                            cx,
                            &ElementId::NamedInteger(id.clone(), prev_ix as u64),
                        );
                        let next_h = focus::handle(
                            window,
                            cx,
                            &ElementId::NamedInteger(id.clone(), next_ix as u64),
                        );
                        let on_prev = on_change.clone();
                        let on_next = on_change.clone();
                        el = el
                            .on_action(move |_: &SegPrev, window, cx| {
                                window.focus(&prev_h);
                                if let Some(f) = &on_prev {
                                    f(prev_ix, window, cx);
                                }
                            })
                            .on_action(move |_: &SegNext, window, cx| {
                                window.focus(&next_h);
                                if let Some(f) = &on_next {
                                    f(next_ix, window, cx);
                                }
                            });
                    }
                }
                focus::wire(el, focus, &seg_id, 14.0, self.theme.focus_ring())
            })
            .collect();

        let root = div()
            .relative()
            .flex()
            .flex_row()
            .flex_shrink()
            .min_w(px(0.0))
            .max_w_full()
            .items_center()
            .gap(px(2.0))
            .p(px(4.0))
            .rounded_full()
            .bg(track)
            .font_family(ty.ui_family)
            .text_size(px(text_size))
            .when(self.disabled, |d| d.opacity(DISABLED_OPACITY))
            .child(indicator.layer(selected_bg, px(Radius::FULL)))
            .children(items);
        crate::layout_probe::mark(
            root,
            crate::layout_probe::BoxKind::Widget,
            id.to_string(),
            false,
        )
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use std::cell::Cell;
    use std::rc::Rc;
    use std::time::Duration;

    use gpui::{Context, Render, TestAppContext, Window, div, px};
    use mk_theme::Theme;

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::layout_probe::{BoxKind, mark};
    use crate::motion::testing::{
        FrameProbe, advance, assert_idle, freeze_clock, reduced_motion_override, render_frame,
        settle,
    };
    use crate::testing::{self, press};

    struct SegHost {
        selected: usize,
        disabled: bool,
        last_changed: Rc<Cell<Option<usize>>>,
    }

    impl Render for SegHost {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let t = Theme::dark();
            let hit = self.last_changed.clone();
            let this = cx.entity();
            let seg = SegmentedControl::new("seg-test", &t, ["Sistema", "Oscuro", "Claro"])
                .selected(self.selected)
                .disabled(self.disabled)
                .on_change(move |ix, _, cx| {
                    hit.set(Some(ix));
                    this.update(cx, |s, cx| {
                        s.selected = ix;
                        cx.notify();
                    });
                });
            mark(
                div().w(px(420.0)).p(px(16.0)).child(seg),
                BoxKind::Region,
                "stage",
                false,
            )
        }
    }

    #[gpui::test]
    fn sliding_indicator_animates_with_swatch_and_idles_at_rest(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let probe_init = FrameProbe::start();
        let last = Rc::new(Cell::new(None));
        let (view, vcx) = testing::open_window(cx, |_, _| SegHost {
            selected: 0,
            disabled: false,
            last_changed: last.clone(),
        });
        probe_init.assert_none("first paint snaps without animation");
        assert_idle(vcx);

        let b0 = testing::bounds_of(vcx, "seg-test-0").unwrap();
        let b2 = testing::bounds_of(vcx, "seg-test-2").unwrap();
        assert_eq!(f32::from(b0.size.height), 28.0);
        assert!(f32::from(b2.origin.x) > f32::from(b0.origin.x));

        // Clicking segment 2 updates selection immediately and starts the 450 ms SWATCH slide.
        testing::click_id(vcx, "seg-test-2");
        assert_eq!(last.get(), Some(2));
        view.read_with(vcx, |v, _| assert_eq!(v.selected, 2));

        let probe_mid = FrameProbe::start();
        advance(Duration::from_millis(120));
        render_frame(vcx);
        assert!(
            probe_mid.requested() > 0,
            "sliding requests frames mid-flight"
        );

        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn reduced_motion_snaps_immediately_and_idles(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let last = Rc::new(Cell::new(None));
        let (_view, vcx) = testing::open_window(cx, |_, _| SegHost {
            selected: 0,
            disabled: false,
            last_changed: last.clone(),
        });
        let probe = FrameProbe::start();
        testing::click_id(vcx, "seg-test-2");
        assert_eq!(last.get(), Some(2));
        probe.assert_none("reduced motion requests 0 frames");
        assert_idle(vcx);
    }

    #[gpui::test]
    fn keyboard_tab_and_arrows_move_focus_and_selection(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let last = Rc::new(Cell::new(None));
        let (view, vcx) = testing::open_window(cx, |_, _| SegHost {
            selected: 0,
            disabled: false,
            last_changed: last.clone(),
        });
        // Tab into segment 0, Right moves focus & selection to 1, Right to 2, Right wraps to 0.
        press(vcx, "tab right");
        assert_eq!(last.get(), Some(1));
        view.read_with(vcx, |v, _| assert_eq!(v.selected, 1));

        press(vcx, "right");
        assert_eq!(last.get(), Some(2));
        press(vcx, "right");
        assert_eq!(last.get(), Some(0));
        press(vcx, "left");
        assert_eq!(last.get(), Some(2));

        // Tab moves through segments in order and Enter selects.
        press(vcx, "tab enter");
        assert_eq!(last.get(), Some(0));
    }

    #[gpui::test]
    fn disabled_control_is_inert_and_skipped_by_tab(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let last = Rc::new(Cell::new(None));
        let (view, vcx) = testing::open_window(cx, |_, _| SegHost {
            selected: 0,
            disabled: true,
            last_changed: last.clone(),
        });
        testing::click_id(vcx, "seg-test-2");
        assert_eq!(last.get(), None);
        view.read_with(vcx, |v, _| assert_eq!(v.selected, 0));

        press(vcx, "tab enter right");
        assert_eq!(last.get(), None);
    }

    #[gpui::test]
    fn layout_audit_passes_for_segmented_control(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let last = Rc::new(Cell::new(None));
        let (_view, vcx) = testing::open_window(cx, |_, _| SegHost {
            selected: 1,
            disabled: false,
            last_changed: last,
        });
        let frame = measure(vcx, 460.0, 200.0);
        let mut bad = Vec::new();
        let at = |msg: &str| format!("segmented: {msg}");
        check_texts(&at, &frame.texts, true, &mut bad);
        audit_scene(&at, &frame, "stage", &["stage"], &mut bad);
        assert!(bad.is_empty(), "layout audit failures:\n{}", bad.join("\n"));
    }

    #[gpui::test]
    fn segment_press_squash_animates_without_changing_outer_bounds(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let last = Rc::new(Cell::new(None));
        let (_view, vcx) = testing::open_window(cx, |_, _| SegHost {
            selected: 0,
            disabled: false,
            last_changed: last,
        });
        assert_idle(vcx);

        let rest = testing::bounds_of(vcx, "seg-test-1").unwrap().size;
        let pos = testing::bounds_of(vcx, "seg-test-1").unwrap().center();
        vcx.simulate_mouse_down(pos, MouseButton::Left, gpui::Modifiers::none());
        render_frame(vcx);
        advance(crate::motion::PRESS_DOWN);
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(
            probe.requested() > 0,
            "segment press_squash requests frames"
        );
        assert_eq!(
            testing::bounds_of(vcx, "seg-test-1").unwrap().size,
            rest,
            "outer segment box keeps resting size for SlideIndicator"
        );
        vcx.simulate_mouse_up(pos, MouseButton::Left, gpui::Modifiers::none());
        settle(vcx);
        assert_idle(vcx);
    }
}
