//! `SwatchRow` and WCAG contrast helpers.

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    App, ClickEvent, ElementId, IntoElement, MouseButton, RenderOnce, Rgba, SharedString, Window,
    div, prelude::*, px, size,
};
use mk_theme::Theme;

use crate::focus;
use crate::motion::{self, Tween, ease};

type IndexFn = Rc<dyn Fn(usize, &mut Window, &mut App) + 'static>;

const SWATCH_SIZE: f32 = 24.0;
const SWATCH_POP_DURATION: Duration = Duration::from_millis(300);

struct SwatchAnimState {
    pressed_at: Option<Instant>,
    sel: Tween<f32>,
}

/// A row of round color swatches (accent choices). The selected one gets a `text` colored ring.
///
/// ```ignore
/// SwatchRow::new("accent", &theme, [rgb(0x00AAFF), rgb(0x7FCB8F)])
///     .selected(Some(0))
///     .on_select(|ix, _, cx| { /* store ix */ })
/// ```
#[derive(IntoElement)]
pub struct SwatchRow {
    id: SharedString,
    theme: Theme,
    colors: Vec<Rgba>,
    selected: Option<usize>,
    focusable: bool,
    surface: Option<Rgba>,
    on_select: Option<IndexFn>,
}

/// Below this WCAG contrast ratio against its surface a swatch gets an `outline_soft` ring.
pub const SWATCH_RING_CONTRAST: f32 = 1.5;

fn channel_linear(v: f32) -> f32 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn luminance(c: Rgba) -> f32 {
    0.2126 * channel_linear(c.r) + 0.7152 * channel_linear(c.g) + 0.0722 * channel_linear(c.b)
}

/// WCAG contrast ratio of two colors (1.0 ..= 21.0).
pub fn contrast(a: Rgba, b: Rgba) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// Does a swatch of `color` melt into `surfaces` (contrast under [`SWATCH_RING_CONTRAST`] with any of them)?
pub(crate) fn swatch_needs_ring(color: Rgba, surfaces: &[Rgba]) -> bool {
    surfaces
        .iter()
        .any(|s| contrast(color, *s) < SWATCH_RING_CONTRAST)
}

impl SwatchRow {
    pub fn new(
        id: impl Into<SharedString>,
        theme: &Theme,
        colors: impl IntoIterator<Item = Rgba>,
    ) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            colors: colors.into_iter().collect(),
            selected: None,
            focusable: true,
            surface: None,
            on_select: None,
        }
    }

    /// The surface the row sits on. A swatch whose contrast against it is under 1.5:1 (near-white
    /// on a light surface, near-black on a dark one) gets an `outline_soft` ring. Without it the
    /// check runs against `bg`, `surface_1` and `surface_2`, so it holds in every mode.
    pub fn surface(mut self, surface: Rgba) -> Self {
        self.surface = Some(surface);
        self
    }

    /// Keyboard focus: every swatch is a tab stop (`Enter` / `Space` pick it) and shows the ring.
    /// On by default.
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    pub fn selected(mut self, selected: Option<usize>) -> Self {
        self.selected = selected;
        self
    }

    pub fn on_select(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for SwatchRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = self.theme.colors;
        let id = self.id;
        let on_select = self.on_select;
        let selected = self.selected;
        let interactive = on_select.is_some();
        let focusable = self.focusable && interactive;
        let surfaces: Vec<Rgba> = match self.surface {
            Some(s) => vec![s],
            None => vec![c.bg, c.surface_1, c.surface_2],
        };
        let swatch_box = size(px(SWATCH_SIZE), px(SWATCH_SIZE));
        let items: Vec<_> = self
            .colors
            .into_iter()
            .enumerate()
            .map(|(ix, color)| {
                let on_select = on_select.clone();
                let is_sel = selected == Some(ix);
                let ring = swatch_needs_ring(color, &surfaces);
                let sw_id = ElementId::NamedInteger(id.clone(), ix as u64);
                let focus = focusable.then(|| focus::handle(window, cx, &sw_id));
                let anim_id = ElementId::NamedChild(
                    Box::new(sw_id.clone()),
                    SharedString::new_static("swatch-anim"),
                );
                let anim = window.use_keyed_state(anim_id, cx, |_, _| SwatchAnimState {
                    pressed_at: None,
                    sel: Tween::new(if is_sel { 1.0 } else { 0.0 }),
                });
                let (pressed_at, sel_p) = anim.update(cx, |s, _| {
                    s.sel.to(
                        if is_sel { 1.0 } else { 0.0 },
                        SWATCH_POP_DURATION,
                        ease::POP,
                    );
                    (s.pressed_at, s.sel.tick(window))
                });
                let squashing = interactive
                    && !motion::reduced_motion()
                    && motion::squash_running(pressed_at, motion::now());
                let dot_size = motion::lerp(18.0, 12.0, sel_p).max(4.0);
                let ring_alpha = sel_p.clamp(0.0, 1.0);

                let visual = div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .when(ring_alpha > 0.01, |d| {
                        d.border_2().border_color(Rgba {
                            a: c.text.a * ring_alpha,
                            ..c.text
                        })
                    })
                    .child(
                        div()
                            .size(px(dot_size))
                            .rounded_full()
                            .bg(color)
                            .when(ring, |d| d.border_1().border_color(c.outline_soft)),
                    );

                let inner = if squashing {
                    motion::press_squash(visual, swatch_box, pressed_at).into_any_element()
                } else {
                    visual.into_any_element()
                };

                let anim_down = anim.clone();
                let anim_click = anim;
                let mut el = div()
                    .id(sw_id.clone())
                    .occlude()
                    .size(px(SWATCH_SIZE))
                    .flex_none()
                    .rounded_full()
                    .when(interactive, |d| {
                        d.cursor_pointer()
                            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                if !motion::reduced_motion() {
                                    anim_down.update(cx, |s, _| {
                                        s.pressed_at = Some(motion::now());
                                    });
                                    window.refresh();
                                }
                            })
                    })
                    .child(inner);
                if interactive {
                    el = el.on_click(move |ev: &ClickEvent, window, cx| {
                        if !motion::reduced_motion() && matches!(ev, ClickEvent::Keyboard(_)) {
                            anim_click.update(cx, |s, _| s.pressed_at = Some(motion::now()));
                            window.refresh();
                        }
                        if let Some(f) = &on_select {
                            f(ix, window, cx);
                        }
                    });
                }
                focus::wire(el, focus, &sw_id, 12.0, self.theme.focus_ring())
            })
            .collect();
        let row = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .children(items);
        crate::layout_probe::mark(
            row,
            crate::layout_probe::BoxKind::Widget,
            id.to_string(),
            false,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swatches_that_melt_into_the_surface_get_a_ring_in_every_mode() {
        use mk_theme::{Theme, rgb};
        let (dark, light, oled) = (Theme::dark(), Theme::light(), Theme::oled());
        let white = rgb(0xFFFFFF);
        let near_white = rgb(0xF6F6F8);
        let black = rgb(0x000000);
        let surfaces = |t: &Theme| [t.colors.bg, t.colors.surface_1, t.colors.surface_2];
        // Light mode: white and near-white vanish into the surfaces.
        assert!(swatch_needs_ring(white, &surfaces(&light)));
        assert!(swatch_needs_ring(near_white, &surfaces(&light)));
        // Dark and OLED: a near-black swatch does.
        assert!(swatch_needs_ring(black, &surfaces(&oled)));
        assert!(swatch_needs_ring(rgb(0x1A1A1E), &surfaces(&dark)));
        // The accent reads on all of them: no ring.
        for t in [&dark, &light, &oled] {
            assert!(!swatch_needs_ring(rgb(0x00AAFF), &surfaces(t)));
            assert!(!swatch_needs_ring(rgb(0xE5484D), &surfaces(t)));
        }
        // An explicit surface replaces the default set.
        assert!(swatch_needs_ring(white, &[white]));
        assert!(!swatch_needs_ring(white, &[black]));
        assert!((contrast(white, black) - 21.0).abs() < 1e-3);
    }

    #[gpui::test]
    fn swatch_row_press_squash_and_pop_animate_and_settle_idle(cx: &mut gpui::TestAppContext) {
        use gpui::{Context, Render, div};
        use mk_theme::{Theme, rgb};

        use crate::layout_audit::{audit_scene, check_texts, measure};
        use crate::layout_probe::{BoxKind, mark};
        use crate::motion::PRESS_DOWN;
        use crate::motion::testing::{
            FrameProbe, advance, assert_idle, freeze_clock, reduced_motion_override, render_frame,
            settle,
        };
        use crate::testing::{bounds_of, click_id, open_window};

        struct SwatchHost {
            selected: Option<usize>,
        }

        impl Render for SwatchHost {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let t = Theme::dark();
                let this = cx.entity();
                let row =
                    SwatchRow::new("sw-test", &t, [rgb(0x00AAFF), rgb(0x7FCB8F), rgb(0xE5484D)])
                        .selected(self.selected)
                        .on_select(move |ix, _, cx| {
                            this.update(cx, |h, cx| {
                                h.selected = Some(ix);
                                cx.notify();
                            });
                        });
                mark(
                    div().w(px(240.0)).p(px(12.0)).child(row),
                    BoxKind::Region,
                    "stage",
                    false,
                )
            }
        }

        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let probe_init = FrameProbe::start();
        let (view, vcx) = open_window(cx, |_, _| SwatchHost { selected: Some(0) });
        probe_init.assert_none("first paint snaps without animation");
        assert_idle(vcx);

        let pos = bounds_of(vcx, "sw-test-2").unwrap().center();
        vcx.simulate_mouse_down(pos, MouseButton::Left, gpui::Modifiers::none());
        render_frame(vcx);
        advance(PRESS_DOWN);
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0, "swatch press_squash requests frames");
        vcx.simulate_mouse_up(pos, MouseButton::Left, gpui::Modifiers::none());
        render_frame(vcx);
        assert_eq!(view.read_with(vcx, |v, _| v.selected), Some(2));
        settle(vcx);
        assert_idle(vcx);

        let frame = measure(vcx, 260.0, 120.0);
        let mut bad = Vec::new();
        let at = |m: &str| format!("swatch: {m}");
        check_texts(&at, &frame.texts, true, &mut bad);
        audit_scene(&at, &frame, "stage", &["stage"], &mut bad);
        assert!(bad.is_empty(), "layout audit failures: {bad:?}");

        let _rm = reduced_motion_override(true);
        let probe_rm = FrameProbe::start();
        click_id(vcx, "sw-test-1");
        assert_eq!(view.read_with(vcx, |v, _| v.selected), Some(1));
        probe_rm.assert_none("reduced motion snaps swatch selection");
        assert_idle(vcx);
    }
}
