//! `ThemePicker`: palette swatches that animate from circles (`32 × 32 px`, radius `16 px`) into
//! rounded squares (`10 px` radius, `500 ms` [`ease::SWATCH`]) when selected, with staggered
//! `Pop` entrance, `press_squash`, keyboard focus rings (`focus::wire`), and full keyboard
//! navigation (`Tab`, `Left`/`Right`, `Enter`/`Space`).

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, ElementId, FocusHandle, IntoElement, KeyDownEvent, MouseButton, ParentElement,
    RenderOnce, SharedString, Styled, Window, div, prelude::*, px, size,
};
use mk_theme::{Palette, PaletteId, Theme, rgb};

use crate::button::{is_squashing, press_state};
use crate::focus;
use crate::layout_probe::{BoxKind, mark};
use crate::motion::{self, Enter, Interaction, Stagger, Tween, ease, state_layer};
use crate::swatch::swatch_needs_ring;

type PaletteFn = Rc<dyn Fn(PaletteId, &mut Window, &mut App) + 'static>;

/// Swatch diameter in logical pixels (`32 × 32 px`).
pub const SWATCH_SIZE: f32 = 32.0;
/// Gap between swatches in logical pixels.
pub const SWATCH_GAP: f32 = 8.0;
/// Resting corner radius (`SWATCH_SIZE / 2.0`, full circle).
pub const RADIUS_REST: f32 = 16.0;
/// Hovered corner radius for unselected swatches (gentle squircle morph).
pub const RADIUS_HOVER: f32 = 13.0;
/// Selected corner radius (rounded square).
pub const RADIUS_SELECTED: f32 = 10.0;
/// Duration of the corner-radius morph (`500 ms` with [`ease::SWATCH`]).
pub const RADIUS_DURATION: Duration = Duration::from_millis(500);
/// Staggered entrance timing (`260 ms` per swatch, `10 ms` apart).
pub const ENTRY_STAGGER: Stagger = Stagger::new(
    Duration::from_millis(260),
    Duration::from_millis(10),
    Duration::ZERO,
);

fn radius_anim_key(root: &ElementId, slug: &'static str) -> ElementId {
    ElementId::NamedChild(
        Box::new(root.clone()),
        SharedString::from(format!("tp-radius-{slug}")),
    )
}

struct SwatchAnimState {
    radius: Tween<f32>,
    hovered: bool,
    initialized: bool,
}

impl SwatchAnimState {
    fn new(selected: bool) -> Self {
        let initial = if selected {
            RADIUS_SELECTED
        } else {
            RADIUS_REST
        };
        Self {
            radius: Tween::new(initial),
            hovered: false,
            initialized: false,
        }
    }

    fn sync(&mut self, selected: bool, window: &Window) -> f32 {
        let target = if selected {
            RADIUS_SELECTED
        } else if self.hovered {
            RADIUS_HOVER
        } else {
            RADIUS_REST
        };
        if !self.initialized {
            self.radius.set(target);
            self.initialized = true;
        } else {
            self.radius.to(target, RADIUS_DURATION, ease::SWATCH);
        }
        self.radius.tick(window).max(0.0)
    }
}

/// Stateless palette selector showing `32 px` color swatches.
///
/// By default it renders the 10 visible palettes from [`Palette::all()`] (`!p.hidden`); enable
/// [`ThemePicker::show_hidden`] for all 19 or provide a custom slice with [`ThemePicker::palettes`].
/// The selected swatch morphs from a `16 px` circle to a `10 px` rounded square in `500 ms` with
/// [`ease::SWATCH`] and receives a `2 px` ring in `theme.focus_ring()`.
///
/// ```ignore
/// ThemePicker::new("theme-picker", &theme)
///     .selected(palette_id)
///     .on_select(|id, _, cx| { /* apply Theme::from_palette(id, mode) */ })
/// ```
#[derive(IntoElement)]
pub struct ThemePicker {
    id: SharedString,
    theme: Theme,
    selected: Option<PaletteId>,
    show_hidden: bool,
    palettes: Option<&'static [Palette]>,
    entered_at: Option<Instant>,
    disabled: bool,
    focusable: bool,
    on_select: Option<PaletteFn>,
}

impl ThemePicker {
    /// Creates a new [`ThemePicker`] filtering out hidden palettes by default.
    pub fn new(id: impl Into<SharedString>, theme: &Theme) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            selected: None,
            show_hidden: false,
            palettes: None,
            entered_at: None,
            disabled: false,
            focusable: true,
            on_select: None,
        }
    }

    /// Marks `id` as the currently selected palette.
    #[must_use]
    pub fn selected(mut self, id: PaletteId) -> Self {
        self.selected = Some(id);
        self
    }

    /// Sets an optional selected palette (`None` leaves all swatches unselected).
    #[must_use]
    pub fn selected_opt(mut self, id: Option<PaletteId>) -> Self {
        self.selected = id;
        self
    }

    /// Includes hidden palettes from [`Palette::all()`] when no custom slice is set (`false` by
    /// default).
    #[must_use]
    pub fn show_hidden(mut self, show: bool) -> Self {
        self.show_hidden = show;
        self
    }

    /// Overrides the palette list with a custom static slice (shown in the slice's order).
    #[must_use]
    pub fn palettes(mut self, palettes: &'static [Palette]) -> Self {
        self.palettes = Some(palettes);
        self
    }

    /// Starts the staggered `Pop` entrance from `entered_at` (`None` renders settled at once).
    #[must_use]
    pub fn entered_at(mut self, entered_at: Option<Instant>) -> Self {
        self.entered_at = entered_at;
        self
    }

    /// Dimmed (`DISABLED_OPACITY`), inert, and not focusable.
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Keyboard focus (`Tab` stop, `Left`/`Right` navigation, `Enter`/`Space` select, ring via
    /// [`focus::wire`]). On by default when interactive.
    #[must_use]
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// Callback invoked with the chosen [`PaletteId`] on click or `Enter` / `Space`.
    #[must_use]
    pub fn on_select(mut self, f: impl Fn(PaletteId, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }

    /// Returns the palettes that will be rendered according to `palettes` and `show_hidden`.
    pub fn resolved_palettes(&self) -> Vec<&'static Palette> {
        match self.palettes {
            Some(list) => list.iter().collect(),
            None => Palette::all()
                .iter()
                .filter(|p| self.show_hidden || !p.hidden)
                .collect(),
        }
    }
}

impl RenderOnce for ThemePicker {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        crate::ensure_init(cx);
        let palettes = self.resolved_palettes();
        let len = palettes.len();
        let c = self.theme.colors;
        let ring_color = self.theme.focus_ring();
        let root_id = ElementId::from(self.id.clone());
        let enabled = !self.disabled;
        let interactive = enabled && self.on_select.is_some();
        let focusable = interactive && self.focusable;
        let surfaces = [c.bg, c.surface_1, c.surface_2];
        let swatch_size = size(px(SWATCH_SIZE), px(SWATCH_SIZE));

        let handles: Vec<Option<FocusHandle>> = (0..len)
            .map(|ix| {
                let sw_id = ElementId::NamedInteger(self.id.clone(), ix as u64);
                focusable.then(|| focus::handle(window, cx, &sw_id))
            })
            .collect();

        let items: Vec<AnyElement> = palettes
            .into_iter()
            .enumerate()
            .map(|(ix, palette)| {
                let sw_id = ElementId::NamedInteger(self.id.clone(), ix as u64);
                let is_sel = self.selected == Some(palette.id);

                let anim =
                    window.use_keyed_state(radius_anim_key(&root_id, palette.slug), cx, |_, _| {
                        SwatchAnimState::new(is_sel)
                    });
                let radius = anim.update(cx, |s, _| s.sync(is_sel, window));

                let ps_entity = press_state(window, cx, &sw_id);
                let ps_val = *ps_entity.read(cx);
                let squashing = is_squashing(ps_val, interactive);
                let enter_active = !motion::reduced_motion()
                    && self.entered_at.is_some_and(|start| {
                        !ENTRY_STAGGER
                            .is_done(motion::now().saturating_duration_since(start), ix + 1)
                    });

                let seed = rgb(palette.seed);
                let hover_bg = state_layer(c.text, seed, Interaction::Hover);
                let press_bg = state_layer(c.text, seed, Interaction::Press);
                let needs_contrast_ring = !is_sel && swatch_needs_ring(seed, &surfaces);
                let inner_radius = (radius - 3.0).max(2.0);
                let group = SharedString::from(format!("mk-tp-{}", anim.entity_id().as_u64()));

                let mut el = div()
                    .id(sw_id.clone())
                    .block_mouse_except_scroll()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(radius))
                    .when(squashing.is_some() || enter_active, |d| d.size_full())
                    .when(squashing.is_none() && !enter_active, |d| {
                        d.size(px(SWATCH_SIZE))
                    })
                    .when(interactive, |d| d.cursor_pointer())
                    .when(is_sel, |d| {
                        d.group(group.clone())
                            .border_2()
                            .border_color(ring_color)
                            .p(px(2.0))
                            .bg(c.bg)
                            .child(
                                div()
                                    .size_full()
                                    .rounded(px(inner_radius))
                                    .bg(seed)
                                    .when(interactive, |inner| {
                                        inner.group_hover(group, move |s| s.bg(hover_bg))
                                    }),
                            )
                    })
                    .when(!is_sel, |d| {
                        d.bg(seed)
                            .when(needs_contrast_ring, |d| {
                                d.border_1().border_color(c.outline_soft)
                            })
                            .when(interactive, |d| {
                                d.hover(move |s| s.bg(hover_bg))
                                    .active(move |s| s.bg(press_bg))
                            })
                    });

                if interactive {
                    let anim_hover = anim;
                    let ps_down = ps_entity;
                    el = el
                        .on_hover(move |hovered, window, cx| {
                            let changed = anim_hover.update(cx, |s, _| {
                                if s.hovered != *hovered {
                                    s.hovered = *hovered;
                                    true
                                } else {
                                    false
                                }
                            });
                            if changed {
                                window.refresh();
                            }
                        })
                        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                            ps_down.update(cx, |s, _| {
                                s.pressed_at = Some(motion::now());
                                s.last_size = Some(swatch_size);
                            });
                            window.refresh();
                        });
                    if let Some(cb) = self.on_select.clone() {
                        let pid = palette.id;
                        el = el.on_click(move |_, window, cx| cb(pid, window, cx));
                    }
                }

                if focusable && len > 1 {
                    let prev_ix = (ix + len - 1) % len;
                    let next_ix = (ix + 1) % len;
                    let prev_h = handles[prev_ix].clone();
                    let next_h = handles[next_ix].clone();
                    el = el.on_key_down(move |ev: &KeyDownEvent, window, cx| {
                        let m = ev.keystroke.modifiers;
                        if m.control || m.alt || m.platform || m.function {
                            return;
                        }
                        let target = match ev.keystroke.key.as_str() {
                            "left" => prev_h.as_ref(),
                            "right" => next_h.as_ref(),
                            _ => None,
                        };
                        if let Some(h) = target {
                            cx.stop_propagation();
                            window.focus(h);
                        }
                    });
                }

                let wired = focus::wire(el, handles[ix].clone(), &sw_id, radius, ring_color);
                let pressed = if let Some(sz) = squashing {
                    motion::press_squash(wired, sz, ps_val.pressed_at).into_any_element()
                } else {
                    wired.into_any_element()
                };

                if self.entered_at.is_some() {
                    motion::enter_with(
                        pressed,
                        Enter::Pop,
                        Some(swatch_size),
                        ix,
                        ENTRY_STAGGER,
                        self.entered_at,
                    )
                    .size(px(SWATCH_SIZE))
                    .flex_none()
                    .into_any_element()
                } else {
                    pressed
                }
            })
            .collect();

        let root = div()
            .id(root_id)
            .max_w_full()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(SWATCH_GAP))
            .when(self.disabled, |d| d.opacity(crate::DISABLED_OPACITY))
            .children(items);

        mark(root, BoxKind::Widget, self.id.to_string(), false)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{Context, Render, TestAppContext};

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::motion::testing::{
        FrameProbe, advance, assert_idle, freeze_clock, reduced_motion_override, render_frame,
        settle,
    };
    use crate::testing::{bounds_of, click_id, open_window, press};

    struct Host {
        theme: Theme,
        selected: PaletteId,
        show_hidden: bool,
        palettes: Option<&'static [Palette]>,
        entered_at: Option<Instant>,
        disabled: bool,
        last_selected: Rc<Cell<Option<PaletteId>>>,
    }

    impl Host {
        fn new(last_selected: Rc<Cell<Option<PaletteId>>>) -> Self {
            Self {
                theme: Theme::dark(),
                selected: PaletteId::Blue,
                show_hidden: false,
                palettes: None,
                entered_at: None,
                disabled: false,
                last_selected,
            }
        }
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let this = cx.entity();
            let last = self.last_selected.clone();
            let mut picker = ThemePicker::new("tp-test", &self.theme)
                .selected(self.selected)
                .show_hidden(self.show_hidden)
                .entered_at(self.entered_at)
                .disabled(self.disabled)
                .on_select(move |pid, _, cx| {
                    last.set(Some(pid));
                    this.update(cx, |h, cx| {
                        h.selected = pid;
                        cx.notify();
                    });
                });
            if let Some(list) = self.palettes {
                picker = picker.palettes(list);
            }
            mark(
                div().w_full().p(px(16.0)).child(picker),
                BoxKind::Region,
                "stage",
                false,
            )
        }
    }

    #[test]
    fn show_hidden_and_custom_palettes_filter_correctly() {
        let t = Theme::dark();
        let default_list = ThemePicker::new("tp", &t).resolved_palettes();
        assert_eq!(default_list.len(), 10);
        assert!(default_list.iter().all(|p| !p.hidden));

        let all_list = ThemePicker::new("tp", &t)
            .show_hidden(true)
            .resolved_palettes();
        assert_eq!(all_list.len(), Palette::all().len());
        assert_eq!(all_list.len(), 19);

        let custom = &Palette::all()[..3];
        let custom_list = ThemePicker::new("tp", &t)
            .palettes(custom)
            .resolved_palettes();
        assert_eq!(custom_list.len(), 3);
        assert_eq!(custom_list[0].id, PaletteId::Black);
    }

    #[gpui::test]
    fn selection_morphs_radius_with_swatch_ease_and_idles_at_rest(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let last = Rc::new(Cell::new(None));
        let probe_init = FrameProbe::start();
        let (view, vcx) = open_window(cx, |_, _| Host::new(last.clone()));
        probe_init.assert_none("first paint snaps without animation");
        assert_idle(vcx);

        // Verify swatch bounds are 32x32 px.
        let b0 = bounds_of(vcx, "tp-test-0").unwrap();
        let b1 = bounds_of(vcx, "tp-test-1").unwrap();
        assert_eq!(f32::from(b0.size.width), SWATCH_SIZE);
        assert_eq!(f32::from(b0.size.height), SWATCH_SIZE);
        assert!(f32::from(b1.origin.x) > f32::from(b0.origin.x));

        // Selecting swatch 1 (Purple) triggers callback immediately and starts the 500 ms radius tween.
        click_id(vcx, "tp-test-1");
        assert_eq!(last.get(), Some(PaletteId::Purple));
        view.read_with(vcx, |h, _| assert_eq!(h.selected, PaletteId::Purple));

        let probe_mid = FrameProbe::start();
        advance(Duration::from_millis(120));
        render_frame(vcx);
        assert!(
            probe_mid.requested() > 0,
            "radius morphing requests frames mid-flight"
        );

        // Check Tween math with ease::SWATCH overshoot at 500 ms.
        let mut tw = Tween::new(RADIUS_REST);
        let t0 = motion::now();
        tw.to_at(RADIUS_SELECTED, RADIUS_DURATION, ease::SWATCH, t0);
        let mid = tw.value_at(t0 + Duration::from_millis(250));
        assert!(
            mid < RADIUS_SELECTED,
            "ease::SWATCH should overshoot below 10.0 px mid-flight, got {mid}"
        );
        assert_eq!(tw.value_at(t0 + RADIUS_DURATION), RADIUS_SELECTED);

        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn staggered_entry_animates_then_idles(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let last = Rc::new(Cell::new(None));
        let start = motion::now();
        let (_view, vcx) = open_window(cx, |_, _| {
            let mut h = Host::new(last.clone());
            h.entered_at = Some(start);
            h
        });

        let probe = FrameProbe::start();
        advance(Duration::from_millis(50));
        render_frame(vcx);
        assert!(probe.requested() > 0, "staggered entry requests frames");

        advance(ENTRY_STAGGER.total(10) + Duration::from_millis(50));
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn keyboard_tab_arrows_enter_and_space_navigate_and_select(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let last = Rc::new(Cell::new(None));
        let (view, vcx) = open_window(cx, |_, _| Host::new(last.clone()));

        // Tab -> swatch 0 (Blue), Right -> swatch 1 (Purple), Enter -> selects Purple.
        press(vcx, "tab right enter");
        assert_eq!(last.get(), Some(PaletteId::Purple));
        view.read_with(vcx, |h, _| assert_eq!(h.selected, PaletteId::Purple));

        // Right -> swatch 2 (Neogreen), Space -> selects Neogreen.
        press(vcx, "right space");
        assert_eq!(last.get(), Some(PaletteId::Neogreen));

        // Left -> swatch 1 (Purple), Enter -> selects Purple.
        press(vcx, "left enter");
        assert_eq!(last.get(), Some(PaletteId::Purple));

        // Wrapping: Left from 1 -> 0, Left from 0 -> 9 (Oled), Space -> selects Oled.
        press(vcx, "left left space");
        assert_eq!(last.get(), Some(PaletteId::Oled));

        // Disabled ignores clicks and keyboard.
        view.update(vcx, |h, cx| {
            h.disabled = true;
            cx.notify();
        });
        render_frame(vcx);
        click_id(vcx, "tp-test-0");
        press(vcx, "tab right enter");
        assert_eq!(last.get(), Some(PaletteId::Oled));
    }

    #[gpui::test]
    fn reduced_motion_snaps_immediately_with_zero_frames(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let last = Rc::new(Cell::new(None));
        let start = motion::now();
        let (view, vcx) = open_window(cx, |_, _| {
            let mut h = Host::new(last.clone());
            h.entered_at = Some(start);
            h
        });
        assert_idle(vcx);

        let probe = FrameProbe::start();
        click_id(vcx, "tp-test-2");
        assert_eq!(last.get(), Some(PaletteId::Neogreen));
        view.read_with(vcx, |h, _| assert_eq!(h.selected, PaletteId::Neogreen));
        probe.assert_none("reduced motion requests 0 frames on selection");
        assert_idle(vcx);
    }

    #[gpui::test]
    fn layout_audit_passes_for_visible_and_hidden_palettes(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        for (show_hidden, width) in [(false, 560.0), (true, 560.0), (true, 260.0)] {
            let last = Rc::new(Cell::new(None));
            let (_view, vcx) = open_window(cx, move |_, _| {
                let mut h = Host::new(last.clone());
                h.show_hidden = show_hidden;
                h
            });
            let frame = measure(vcx, width, 240.0);
            let mut bad = Vec::new();
            let at = |msg: &str| format!("theme_picker(hidden={show_hidden}, w={width}): {msg}");
            check_texts(&at, &frame.texts, true, &mut bad);
            audit_scene(&at, &frame, "stage", &["stage"], &mut bad);
            assert!(bad.is_empty(), "layout audit failures:\n{}", bad.join("\n"));
        }
    }
}
