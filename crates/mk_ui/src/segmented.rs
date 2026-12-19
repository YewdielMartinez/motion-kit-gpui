//! `SegmentedControl` and `Segment`: a row of mutually exclusive options on a tonal track.
//!
//! Stateless: the caller owns the value and re-renders from the `on_change` callback.
//! The selected capsule (`Theme::selected_fill()` / `Theme::on_selected()`) slides smoothly across
//! options via [`SlideIndicator`] (`SIGNATURE` over 450 ms, the web `slideIndicator`; 0 frames at
//! rest, snaps under reduced motion). Every enabled segment is a `Tab` stop (`Enter` / `Space` select) and `Left` / `Right`
//! arrow keys move focus and selection between segments. Like the web `.mk-segmented`
//! (`css/controls/segmented.css`): 40 px segments with 16 px sides and an 8 px icon gap, the label
//! colour fading in 0.25 s (`transition: color 0.25s ease`) and no hover tint.

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, ElementId, IntoElement, RenderOnce, Rgba, SharedString, Window, actions, div, prelude::*,
    px,
};
use mk_theme::{Radius, Theme, tokens};

use crate::focus;
use crate::motion::{DISABLED_OPACITY, IndicatorMotion, SlideIndicator, Tween, ease};
use crate::press_wiring::Press;

/// Segment height (`height: 40px`, `segmented.css:27`); 28 px when [`SegmentedControl::compact`].
pub(crate) const SEGMENT_HEIGHT: f32 = 40.0;
/// Segment sides (`padding: 0 16px`, `segmented.css:28`).
pub(crate) const SEGMENT_PAD: f32 = 16.0;
const COMPACT_HEIGHT: f32 = 28.0;
const COMPACT_PAD: f32 = 6.0;
/// The label colour transition (`transition: color 0.25s ease`, `segmented.css:39`).
pub(crate) const LABEL_FADE: Duration = Duration::from_millis(250);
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
/// (no hover tint, as on the web).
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
    /// Test seam: an indicator to drive instead of the keyed one.
    #[cfg(test)]
    indicator: Option<SlideIndicator>,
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
            #[cfg(test)]
            indicator: None,
        }
    }

    /// Drives `indicator` (so a test can read its rectangle).
    #[cfg(test)]
    fn indicator(mut self, indicator: SlideIndicator) -> Self {
        self.indicator = Some(indicator);
        self
    }

    /// Tighter segments (28 px high, 6 px sides, small text instead of the web's 40 px / 16 px):
    /// for a control that has to fit a narrow panel or a header next to other things.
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

/// Corner radius of the sliding pill for segments `height` px tall: a capsule (half the height).
pub(crate) fn indicator_radius(height: f32) -> f32 {
    (height / 2.0).min(Radius::FULL)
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
        // In light mode the soft accent fill is too close to the track: outline the pill.
        let selected_border = (self.theme.mode == mk_theme::Mode::Light)
            .then(|| gpui::Hsla::from(c.accent).opacity(0.7));

        let on_change = self.on_change;
        let id = self.id;
        let enabled = !self.disabled;
        let interactive = enabled && on_change.is_some();
        let focusable = self.focusable && interactive;
        let (height, pad) = if self.compact {
            (COMPACT_HEIGHT, COMPACT_PAD)
        } else {
            (SEGMENT_HEIGHT, SEGMENT_PAD)
        };
        let label = tokens::type_scale::LABEL_LARGE;
        let (text_size, weight) = if self.compact {
            (ty.ui_size_sm, label.font_weight())
        } else {
            (label.size, label.font_weight())
        };

        let indicator_key = ElementId::NamedChild(
            Box::new(ElementId::from(id.clone())),
            SharedString::new_static("slide-indicator"),
        );
        let keyed = window
            .use_keyed_state(indicator_key, cx, |_, _| {
                SlideIndicator::with_motion(IndicatorMotion::SIGNATURE)
            })
            .read(cx)
            .clone();
        #[cfg(test)]
        let indicator = self.indicator.clone().unwrap_or(keyed);
        #[cfg(not(test))]
        let indicator = keyed;

        let len = self.segments.len();
        indicator.truncate_items(len);
        indicator.select((self.selected < len).then_some(self.selected));

        let items: Vec<_> = self
            .segments
            .into_iter()
            .enumerate()
            .map(|(ix, seg)| {
                let selected = ix == self.selected;
                let target_fg = if selected { selected_fg } else { c.muted };
                let on_change_click = on_change.clone();
                let seg_id = ElementId::NamedInteger(id.clone(), ix as u64);
                let focus = focusable.then(|| focus::handle(window, cx, &seg_id));
                let fg = window
                    .use_keyed_state(
                        ElementId::NamedChild(Box::new(seg_id.clone()), "seg-fg".into()),
                        cx,
                        |_, _| Tween::new(target_fg),
                    )
                    .update(cx, |tw, _| {
                        tw.to(target_fg, LABEL_FADE, ease::FLOW);
                        tw.tick(window)
                    });
                let press = Press::new(window, cx, &seg_id, interactive);
                let squashing = press.squashing();

                let inner_id = ElementId::NamedChild(Box::new(seg_id.clone()), "seg-inner".into());
                let inner = div()
                    .id(inner_id)
                    .when(squashing.is_some(), |d| d.size_full())
                    .when(squashing.is_none(), |d| {
                        d.h(px(height)).flex_shrink().min_w(px(0.0))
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
                    .gap(px(8.0))
                    .rounded_full()
                    .text_color(fg)
                    .when_some(seg.icon, |d, i| d.child(icon(i, 16.0, fg)))
                    .child(
                        div()
                            .min_w(px(0.0))
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .child(seg.label),
                    );

                let body = press.wrap(inner, window);
                let el = div()
                    .id(seg_id.clone())
                    .relative()
                    .block_mouse_except_scroll()
                    .h(px(height))
                    .flex()
                    .flex_shrink()
                    .min_w(px(0.0))
                    .rounded_full()
                    .child(indicator.item(ix))
                    .child(body)
                    .when(interactive, |d| d.cursor_pointer());
                let mut el = press.attach(el, window);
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
                focus::wire(el, focus, &seg_id, height / 2.0, self.theme.focus_ring())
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
            .p(px(4.0))
            .rounded_full()
            .bg(track)
            .font_family(ty.ui_family)
            .text_size(px(text_size))
            .font_weight(weight)
            .when(self.disabled, |d| d.opacity(DISABLED_OPACITY))
            // A capsule radius of the segment's own height: the layer paints a raw quad, and a
            // radius past half its height (`Radius::FULL` = 999) left the pill invisible.
            .child(indicator.layer_outlined(
                selected_bg,
                selected_border,
                px(indicator_radius(height)),
            ))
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
                .indicator(seg_indicator())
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
        // `segmented.css:27`: `height: 40px`.
        assert_eq!(f32::from(b0.size.height), SEGMENT_HEIGHT);
        assert!(f32::from(b2.origin.x) > f32::from(b0.origin.x));

        // Clicking segment 2 updates selection immediately and starts the 450 ms SIGNATURE slide.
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
        vcx.simulate_mouse_down(pos, gpui::MouseButton::Left, gpui::Modifiers::none());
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
        vcx.simulate_mouse_up(pos, gpui::MouseButton::Left, gpui::Modifiers::none());
        settle(vcx);
        assert_idle(vcx);
    }

    thread_local! {
        static SEG_INDICATOR: SlideIndicator = SlideIndicator::with_motion(IndicatorMotion::SIGNATURE);
    }

    fn seg_indicator() -> SlideIndicator {
        SEG_INDICATOR.with(Clone::clone)
    }

    #[gpui::test]
    fn indicator_paints_a_capsule_on_the_selected_item_after_the_first_frame(
        cx: &mut TestAppContext,
    ) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (_view, vcx) = testing::open_window(cx, |_, _| SegHost {
            selected: 1,
            disabled: false,
            last_changed: Rc::new(Cell::new(None)),
        });
        assert_idle(vcx);
        let rect = seg_indicator()
            .rect()
            .expect("the pill is placed on the first frame");
        let item = testing::bounds_of(vcx, "seg-test-1").unwrap();
        assert!(rect.size.width > px(0.0) && rect.size.height > px(0.0));
        assert_eq!(rect.size, item.size, "the pill covers the selected segment");
        // A raw quad with a radius past half its height paints nothing: keep it a capsule.
        assert!(indicator_radius(SEGMENT_HEIGHT) <= f32::from(rect.size.height) / 2.0);
    }
}
