//! `FadeIn`: staggered entrance container for lists and card groups.
//!
//! Web parity (`fade-content`): GPUI cannot blur elements, so the web `blurIn` entrance
//! (`opacity` + `blur` + optional `y` rise) is compensated by [`motion::enter_with`] using a
//! squared opacity curve (`e^2`) alongside [`Enter::Rise`] / [`Enter::Pop`] / [`Enter::Soft`].
//! Requests zero animation frames once all children land and completes immediately under
//! [`motion::reduced_motion()`].

use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, ElementId, IntoElement, ParentElement, Pixels, RenderOnce, SharedString,
    Styled, Window, div, prelude::*, px,
};

use crate::motion::{self, Enter, Stagger};

/// Returns `true` when every child in a [`FadeIn`] of `count` items with `stagger` and `delay`
/// starting at `started` has finished entering at `at`.
///
/// Always returns `true` when `started` is `None`, `count == 0`, or [`motion::reduced_motion()`]
/// is active.
///
/// ```
/// use std::time::{Duration, Instant};
/// use mk_ui::fade_in::fade_in_done_at;
/// use mk_ui::motion::Stagger;
///
/// let t0 = Instant::now();
/// assert!(fade_in_done_at(0, Stagger::FLOW, Duration::ZERO, Some(t0), t0));
/// assert!(fade_in_done_at(3, Stagger::FLOW, Duration::ZERO, None, t0));
/// // Stagger::FLOW = 500 ms per item, 50 ms apart; 3 items finish at 2 * 50 + 500 = 600 ms.
/// if !mk_ui::reduced_motion() {
///     assert!(!fade_in_done_at(3, Stagger::FLOW, Duration::ZERO, Some(t0), t0 + Duration::from_millis(599)));
///     assert!(fade_in_done_at(3, Stagger::FLOW, Duration::ZERO, Some(t0), t0 + Duration::from_millis(600)));
/// }
/// ```
pub fn fade_in_done_at(
    count: usize,
    stagger: Stagger,
    delay: Duration,
    started: Option<Instant>,
    at: Instant,
) -> bool {
    if count == 0 || motion::reduced_motion() {
        return true;
    }
    let Some(s) = started else {
        return true;
    };
    let total = delay.saturating_add(stagger.total(count));
    at.checked_duration_since(s)
        .is_some_and(|elapsed| elapsed >= total)
}

#[derive(Clone, Copy)]
struct FadeInState {
    auto_started_at: Option<Instant>,
}

/// Staggered entrance container for a column or row of elements.
///
/// When [`started_at`](Self::started_at) is not called, `FadeIn` automatically records
/// `Some(motion::now())` once on mount in `window.use_keyed_state`, enters smoothly, and settles
/// to zero idle frames once all children have landed. Calling `.started_at(Some(t))` or
/// `.started_at(None)` switches to caller-controlled timing (ideal for replay buttons or static
/// rendering).
///
/// ```
/// use std::time::{Duration, Instant};
/// use gpui::{div, ParentElement, px};
/// use mk_ui::fade_in::FadeIn;
/// use mk_ui::motion::{Enter, Stagger};
///
/// let t0 = Instant::now();
/// let el = FadeIn::new("fade-cards")
///     .kind(Enter::Rise)
///     .stagger(Stagger::FLOW)
///     .delay(Duration::from_millis(40))
///     .gap(px(10.0))
///     .started_at(Some(t0))
///     .child(div().child("Uno"))
///     .child(div().child("Dos"));
/// # let _ = el;
/// ```
#[derive(IntoElement)]
pub struct FadeIn {
    id: ElementId,
    kind: Enter,
    started_at: Option<Instant>,
    started_at_set: bool,
    stagger: Stagger,
    delay: Duration,
    gap: Pixels,
    horizontal: bool,
    children: Vec<AnyElement>,
}

impl FadeIn {
    /// Creates a vertical [`FadeIn`] container (`Enter::Rise`, `Stagger::FLOW`, `8 px` gap).
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            kind: Enter::Rise,
            started_at: None,
            started_at_set: false,
            stagger: Stagger::FLOW,
            delay: Duration::ZERO,
            gap: px(8.0),
            horizontal: false,
            children: Vec::new(),
        }
    }

    /// Sets the entrance kind (`Rise`, `Pop`, or `Soft`; default [`Enter::Rise`]).
    #[must_use]
    pub fn kind(mut self, kind: Enter) -> Self {
        self.kind = kind;
        self
    }

    /// Sets an explicit start instant (`None` skips the entrance immediately).
    ///
    /// When omitted, `FadeIn` captures [`motion::now()`] once on mount and animates automatically.
    #[must_use]
    pub fn started_at(mut self, started_at: Option<Instant>) -> Self {
        self.started_at = started_at;
        self.started_at_set = true;
        self
    }

    /// Sets the [`Stagger`] timing across children (default [`Stagger::FLOW`]).
    #[must_use]
    pub fn stagger(mut self, stagger: Stagger) -> Self {
        self.stagger = stagger;
        self
    }

    /// Adds an extra initial delay before the first child begins entering (default `0 ms`).
    #[must_use]
    pub fn delay(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }

    /// Spacing between children in logical pixels (default `8 px`).
    #[must_use]
    pub fn gap(mut self, gap: Pixels) -> Self {
        self.gap = gap;
        self
    }

    /// Lays children out in a row when `true`, or a column when `false` (default `false`).
    #[must_use]
    pub fn horizontal(mut self, horizontal: bool) -> Self {
        self.horizontal = horizontal;
        self
    }

    /// Appends one child element.
    #[must_use]
    pub fn child(mut self, child: impl IntoElement) -> Self {
        self.children.push(child.into_any_element());
        self
    }

    /// Appends multiple child elements.
    #[must_use]
    pub fn children(mut self, children: impl IntoIterator<Item = impl IntoElement>) -> Self {
        self.children
            .extend(children.into_iter().map(IntoElement::into_any_element));
        self
    }
}

impl RenderOnce for FadeIn {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let at = motion::now();
        let count = self.children.len();
        let state_id = ElementId::NamedChild(
            Box::new(self.id.clone()),
            SharedString::new_static("fade-in-state"),
        );
        let state_entity = window.use_keyed_state(state_id, cx, |_, _| FadeInState {
            auto_started_at: if motion::reduced_motion() {
                None
            } else {
                Some(at)
            },
        });

        let effective_started = if self.started_at_set {
            self.started_at
        } else {
            state_entity.update(cx, |st, _| {
                if let Some(s) = st.auto_started_at
                    && fade_in_done_at(count, self.stagger, self.delay, Some(s), at)
                {
                    st.auto_started_at = None;
                }
                st.auto_started_at
            })
        };

        let active_started = effective_started.filter(|_| !motion::reduced_motion());
        let timing = Stagger::new(
            self.stagger.item,
            self.stagger.gap,
            self.stagger.delay.saturating_add(self.delay),
        );

        let wrapped = self.children.into_iter().enumerate().map(|(ix, child)| {
            if let Some(started) = active_started {
                motion::enter_with(child, self.kind, None, ix, timing, Some(started))
                    .into_any_element()
            } else {
                child
            }
        });

        div()
            .id(self.id)
            .flex()
            .when(self.horizontal, |d| d.flex_row())
            .when(!self.horizontal, |d| d.flex_col())
            .gap(self.gap)
            .children(wrapped)
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Context, Render, TestAppContext};

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::layout_probe::{BoxKind, mark};
    use crate::motion::testing::{
        FrameProbe, advance, assert_idle, freeze_clock, reduced_motion_override, render_frame,
        settle,
    };
    use crate::testing::open_window;

    fn ms(v: u64) -> Duration {
        Duration::from_millis(v)
    }

    #[test]
    fn fade_in_done_at_tracks_none_empty_delay_and_stagger() {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let t0 = motion::now();

        assert!(fade_in_done_at(3, Stagger::FLOW, ms(40), None, t0));
        assert!(fade_in_done_at(0, Stagger::FLOW, ms(40), Some(t0), t0));
        assert!(!fade_in_done_at(
            1,
            Stagger::FLOW,
            Duration::ZERO,
            Some(t0),
            t0 - ms(1)
        ));

        // 3 items, Stagger::FLOW (500ms item, 50ms gap) + 40ms delay -> 40 + 100 + 500 = 640 ms.
        assert!(!fade_in_done_at(
            3,
            Stagger::FLOW,
            ms(40),
            Some(t0),
            t0 + ms(639)
        ));
        assert!(fade_in_done_at(
            3,
            Stagger::FLOW,
            ms(40),
            Some(t0),
            t0 + ms(640)
        ));

        // Stagger::MENU (350ms item, 40ms gap, 100ms stagger delay) + 20ms delay -> 20 + 100 + 40 + 350 = 510 ms.
        assert!(!fade_in_done_at(
            2,
            Stagger::MENU,
            ms(20),
            Some(t0),
            t0 + ms(509)
        ));
        assert!(fade_in_done_at(
            2,
            Stagger::MENU,
            ms(20),
            Some(t0),
            t0 + ms(510)
        ));
    }

    struct AutoHost;

    impl Render for AutoHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            FadeIn::new("auto-fade")
                .children((0..3).map(|i| div().h(px(24.0)).child(format!("Item {i}"))))
        }
    }

    #[gpui::test]
    fn auto_mount_animates_and_settles_to_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();

        let probe = FrameProbe::start();
        let (_view, vcx) = open_window(cx, |_, _| AutoHost);
        assert!(
            probe.requested() > 0,
            "auto-mount should request frames on first render"
        );

        advance(ms(300));
        let mid_probe = FrameProbe::start();
        render_frame(vcx);
        assert!(mid_probe.requested() > 0);

        settle(vcx);
        assert_idle(vcx);
    }

    struct ExplicitHost {
        started_at: Option<Instant>,
        horizontal: bool,
    }

    impl Render for ExplicitHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let fade = FadeIn::new("explicit-fade")
                .kind(Enter::Rise)
                .stagger(Stagger::FLOW)
                .delay(ms(30))
                .gap(px(10.0))
                .horizontal(self.horizontal)
                .started_at(self.started_at)
                .child(div().px(px(8.0)).py(px(4.0)).child("Primera tarjeta"))
                .child(div().px(px(8.0)).py(px(4.0)).child("Segunda tarjeta"))
                .child(div().px(px(8.0)).py(px(4.0)).child("Tercera tarjeta"));

            mark(
                div().w(px(480.0)).p(px(16.0)).child(fade),
                BoxKind::Region,
                "fade-root",
                false,
            )
        }
    }

    #[gpui::test]
    fn started_at_none_is_immediately_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();

        let probe = FrameProbe::start();
        let (_view, vcx) = open_window(cx, |_, _| ExplicitHost {
            started_at: None,
            horizontal: false,
        });
        probe.assert_none("started_at(None) on mount");
        assert_idle(vcx);
    }

    #[gpui::test]
    fn reduced_motion_is_immediately_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();

        let probe = FrameProbe::start();
        let (_auto, vcx_auto) = open_window(cx, |_, _| AutoHost);
        probe.assert_none("auto-mount under reduced motion");
        assert_idle(vcx_auto);

        let probe = FrameProbe::start();
        let t0 = motion::now();
        let (_explicit, vcx_explicit) = open_window(cx, |_, _| ExplicitHost {
            started_at: Some(t0),
            horizontal: true,
        });
        probe.assert_none("explicit started_at under reduced motion");
        assert_idle(vcx_explicit);
    }

    #[gpui::test]
    fn fade_in_passes_layout_audit(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (view, vcx) = open_window(cx, |_, _| ExplicitHost {
            started_at: None,
            horizontal: false,
        });

        for horizontal in [false, true] {
            view.update(vcx, |v, cx| {
                v.horizontal = horizontal;
                cx.notify();
            });
            for w in [420.0_f32, 640.0_f32] {
                let frame = measure(vcx, w, 320.0);
                assert!(
                    frame.settled,
                    "layout did not settle (horizontal={horizontal}, w={w})"
                );
                let mut bad = Vec::new();
                let at = |what: &str| format!("horizontal={horizontal}, w={w}: {what}");
                check_texts(&at, &frame.texts, true, &mut bad);
                audit_scene(&at, &frame, "fade-root", &["fade-root"], &mut bad);
                assert!(bad.is_empty(), "{bad:?}");
            }
        }
    }
}
