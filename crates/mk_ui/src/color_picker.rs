//! `ColorPicker`: complete color selector combining a `20 px` swatch + `Geist Mono` code trigger,
//! an anchored [`Popover`] (or [`ColorPicker::inline`] panel), [`ColorArea`], [`ColorSlider`]
//! (hue and optional alpha), [`ColorField`], and [`SwatchRow`].
//!
//! Keeps an internal [`Hsva`] model in keyed window state so hue and saturation survive greys and
//! black (`s == 0` or `v == 0`). All internal parts stay synchronized: dragging one updates the
//! others smoothly while the dragged control tracks with zero lag, and the trigger swatch fades
//! (`250 ms`) with a [`RollingText`] code readout.

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, BorderStyle, Corners, Edges, ElementId, FontWeight, IntoElement, RenderOnce,
    Rgba, SharedString, Window, canvas, div, fill, prelude::*, px, quad, transparent_black,
};
use mk_icons::{Icon, Rotation, icon_rotated};
use mk_theme::{Radius, Theme, rgb};

use crate::button::{finalize_button, is_squashing, press_state};
use crate::color_area::ColorArea;
use crate::color_field::ColorField;
use crate::color_math::{
    ColorFormat, Hsva, format_color, hsva_to_rgba, paint_checkerboard, rgba_to_hsva_preserving,
    same_color_8bit,
};
use crate::color_slider::{ColorChannel, ColorSlider};
use crate::focus;
use crate::layout_probe::{BoxKind, mark};
use crate::motion::{
    DISABLED_OPACITY, Enter, Interaction, RollingText, Stagger, Tween, ease, enter_with, now,
    state_layer,
};
use crate::popover::{Placement, Popover};
use crate::surface::SectionLabel;
use crate::swatch::SwatchRow;

type RgbaFn = dyn Fn(Rgba, &mut Window, &mut App) + 'static;
type OpenFn = dyn Fn(bool, &mut Window, &mut App) + 'static;

const PANEL_W: f32 = 260.0;
const PANEL_PAD: f32 = 11.0;
const PANEL_BORDER: f32 = 1.0;
const INNER_W: f32 = PANEL_W - (PANEL_PAD + PANEL_BORDER) * 2.0; // 236 px (fits 8 × 24 px + 7 × 6 px = 234 px)
const AREA_H: f32 = 164.0;
const TRIGGER_H: f32 = 36.0;
const TRIGGER_SWATCH_SIZE: f32 = 20.0;
const TRIGGER_SWATCH_RADIUS: f32 = 6.0;
const SWATCH_TRANSITION: Duration = Duration::from_millis(250);

/// Default 8-color preset palette matching motion-kit web.
pub const DEFAULT_SWATCHES: [u32; 8] = [
    0x111111, 0x6B7280, 0xEF4444, 0xF59E0B, 0x22C55E, 0x14B8A6, 0x3B82F6, 0xA855F7,
];

/// Returns the default 8 [`Rgba`] preset swatches of [`ColorPicker`].
pub fn default_swatches() -> Vec<Rgba> {
    DEFAULT_SWATCHES.into_iter().map(rgb).collect()
}

fn normalize_alpha(color: Rgba, alpha: bool) -> Rgba {
    if alpha {
        color
    } else {
        Rgba { a: 1.0, ..color }
    }
}

struct ColorPickerState {
    hsva: Hsva,
    current_rgba: Rgba,
    last_prop_rgba: Rgba,
    last_alpha: bool,
    last_format: ColorFormat,
    open: bool,
    was_open: bool,
    entered_at: Option<Instant>,
    swatch_tween: Tween<Rgba>,
    rolling: RollingText,
}

impl ColorPickerState {
    fn new(initial_color: Rgba, format: ColorFormat, alpha: bool, initial_open: bool) -> Self {
        let rgba = normalize_alpha(initial_color, alpha);
        let hsva = rgba_to_hsva_preserving(rgba, 0.0, 0.0);
        let text = format_color(rgba, format, alpha);
        let mut rolling = RollingText::new(&text);
        rolling.jump_to(&text);
        Self {
            hsva,
            current_rgba: rgba,
            last_prop_rgba: rgba,
            last_alpha: alpha,
            last_format: format,
            open: initial_open,
            was_open: false,
            entered_at: None,
            swatch_tween: Tween::new(rgba),
            rolling,
        }
    }
}

/// Complete color picker with a `20 px` swatch trigger + anchored [`Popover`], or an inline panel.
///
/// ```ignore
/// ColorPicker::new("accent-picker", &theme)
///     .color(color)
///     .alpha(true)
///     .on_change(|next, _, cx| { /* store next */ })
/// ```
#[derive(IntoElement)]
pub struct ColorPicker {
    id: SharedString,
    theme: Theme,
    color: Rgba,
    format: ColorFormat,
    alpha: bool,
    inline: bool,
    swatches: Vec<Rgba>,
    label: Option<SharedString>,
    open: Option<bool>,
    placement: Placement,
    disabled: bool,
    focusable: bool,
    on_change: Option<Rc<RgbaFn>>,
    on_open_change: Option<Rc<OpenFn>>,
}

impl ColorPicker {
    pub fn new(id: impl Into<SharedString>, theme: &Theme) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            color: theme.colors.accent,
            format: ColorFormat::Hex,
            alpha: false,
            inline: false,
            swatches: default_swatches(),
            label: None,
            open: None,
            placement: Placement::BottomStart,
            disabled: false,
            focusable: true,
            on_change: None,
            on_open_change: None,
        }
    }

    /// Current color (defaults to `theme.colors.accent`).
    pub fn color(mut self, color: Rgba) -> Self {
        self.color = color;
        self
    }

    /// Code readout and [`ColorField`] format (defaults to [`ColorFormat::Hex`]).
    pub fn format(mut self, format: ColorFormat) -> Self {
        self.format = format;
        self
    }

    /// Enables the opacity slider and preserves alpha (`false` forces opaque colors).
    pub fn alpha(mut self, alpha: bool) -> Self {
        self.alpha = alpha;
        self
    }

    /// Renders the picker panel directly in place without a trigger button or [`Popover`].
    pub fn inline(mut self, inline: bool) -> Self {
        self.inline = inline;
        self
    }

    /// Preset swatches shown below the field; pass an empty `Vec` (`vec![]`) to hide them.
    pub fn swatches(mut self, swatches: Vec<Rgba>) -> Self {
        self.swatches = swatches;
        self
    }

    /// Optional label shown in the trigger and at the top of the panel.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Controlled open state for the popover (omit to let [`ColorPicker`] manage it internally).
    pub fn open(mut self, open: bool) -> Self {
        self.open = Some(open);
        self
    }

    /// Preferred [`Popover`] placement relative to the trigger (default [`Placement::BottomStart`]).
    pub fn placement(mut self, placement: Placement) -> Self {
        self.placement = placement;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    pub fn on_change(mut self, f: impl Fn(Rgba, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    pub fn on_open_change(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_open_change = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for ColorPicker {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        crate::ensure_init(cx);

        let theme = self.theme;
        let c = theme.colors;
        let ty = theme.typography;
        let ring = theme.focus_ring();
        let id = self.id;
        let el_id = ElementId::from(id.clone());
        let format = self.format;
        let alpha = self.alpha;
        let inline = self.inline;
        let disabled = self.disabled;
        let focusable = self.focusable;
        let prop_color = normalize_alpha(self.color, alpha);
        let controlled_open = self.open;
        let on_change = self.on_change;
        let on_open_change = self.on_open_change;

        let state_key = ElementId::NamedChild(
            Box::new(el_id.clone()),
            SharedString::new_static("mk-color-picker-state"),
        );
        let state_entity = window.use_keyed_state(state_key, cx, |_, _| {
            ColorPickerState::new(
                prop_color,
                format,
                alpha,
                !inline && !disabled && controlled_open.unwrap_or(false),
            )
        });

        let (cur_hsva, cur_rgba, shown_swatch, is_open, entered_at, rolling_el) = state_entity
            .update(cx, |s, _| {
                if !same_color_8bit(prop_color, s.last_prop_rgba) {
                    s.last_prop_rgba = prop_color;
                    if !same_color_8bit(prop_color, s.current_rgba) {
                        s.hsva = rgba_to_hsva_preserving(prop_color, s.hsva.h, s.hsva.s);
                        s.current_rgba = prop_color;
                    }
                }

                let alpha_changed = alpha != s.last_alpha;
                if alpha_changed {
                    s.last_alpha = alpha;
                    if !alpha {
                        s.hsva.a = 1.0;
                        s.current_rgba = Rgba {
                            a: 1.0,
                            ..s.current_rgba
                        };
                    }
                }

                let next_open = if inline || disabled {
                    false
                } else {
                    controlled_open.unwrap_or(s.open)
                };
                s.open = next_open;
                if next_open && !s.was_open {
                    s.entered_at = Some(now());
                } else if !next_open {
                    s.entered_at = None;
                }
                s.was_open = next_open;

                s.swatch_tween
                    .to(s.current_rgba, SWATCH_TRANSITION, ease::FLOW);
                let shown = s.swatch_tween.tick(window);

                let formatted = format_color(s.current_rgba, format, alpha);
                let format_changed = format != s.last_format;
                s.last_format = format;

                let old = std::mem::replace(&mut s.rolling, RollingText::new(""));
                s.rolling = old
                    .font_family(ty.mono_family)
                    .text_size(px(ty.mono_size))
                    .line_height(px(18.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(c.text);

                if format_changed || alpha_changed {
                    s.rolling.jump_to(&formatted);
                } else {
                    s.rolling.set(&formatted);
                }

                let rolling_el = (!inline).then(|| s.rolling.element(window));

                (
                    s.hsva,
                    s.current_rgba,
                    shown,
                    next_open,
                    if inline { None } else { s.entered_at },
                    rolling_el,
                )
            });

        let apply_hsva = {
            let state_entity = state_entity.clone();
            let on_change = on_change.clone();
            move |mut next_hsva: Hsva, window: &mut Window, cx: &mut App| {
                if !alpha {
                    next_hsva.a = 1.0;
                }
                let next_rgba = normalize_alpha(hsva_to_rgba(next_hsva), alpha);
                state_entity.update(cx, |s, _| {
                    s.hsva = next_hsva;
                    s.current_rgba = next_rgba;
                    s.swatch_tween.to(next_rgba, SWATCH_TRANSITION, ease::FLOW);
                });
                if let Some(cb) = &on_change {
                    cb(next_rgba, window, cx);
                }
                window.refresh();
            }
        };

        let apply_rgba = {
            let state_entity = state_entity.clone();
            move |next_rgba: Rgba, window: &mut Window, cx: &mut App| {
                let next_rgba = normalize_alpha(next_rgba, alpha);
                state_entity.update(cx, |s, _| {
                    s.hsva = rgba_to_hsva_preserving(next_rgba, s.hsva.h, s.hsva.s);
                    s.current_rgba = next_rgba;
                    s.swatch_tween.to(next_rgba, SWATCH_TRANSITION, ease::FLOW);
                });
                if let Some(cb) = &on_change {
                    cb(next_rgba, window, cx);
                }
                window.refresh();
            }
        };

        let panel_bg = if inline { c.surface_1 } else { c.surface_2 };
        let label_for_panel = self.label.clone();

        let build_panel = |section_stagger: Option<Instant>| -> AnyElement {
            let mut sections: Vec<AnyElement> = Vec::new();

            if let Some(lbl) = label_for_panel.clone() {
                sections.push(
                    div()
                        .w_full()
                        .child(SectionLabel::new(&theme, lbl))
                        .into_any_element(),
                );
            }

            let area = ColorArea::new(format!("{id}-area"), &theme)
                .hsva(cur_hsva)
                .width(INNER_W)
                .height(AREA_H)
                .disabled(disabled)
                .focusable(focusable && !disabled)
                .on_change_hsva({
                    let apply_hsva = apply_hsva.clone();
                    move |next, window, cx| apply_hsva(next, window, cx)
                });
            sections.push(area.into_any_element());

            let hue = ColorSlider::new(format!("{id}-hue"), &theme)
                .channel(ColorChannel::Hue)
                .hsva(cur_hsva)
                .width(INNER_W)
                .disabled(disabled)
                .focusable(focusable && !disabled)
                .on_change_hsva({
                    let apply_hsva = apply_hsva.clone();
                    move |next, window, cx| apply_hsva(next, window, cx)
                });
            sections.push(hue.into_any_element());

            if alpha {
                let alpha_slider = ColorSlider::new(format!("{id}-alpha"), &theme)
                    .channel(ColorChannel::Alpha)
                    .hsva(cur_hsva)
                    .width(INNER_W)
                    .disabled(disabled)
                    .focusable(focusable && !disabled)
                    .on_change_hsva(move |next, window, cx| apply_hsva(next, window, cx));
                sections.push(alpha_slider.into_any_element());
            }

            let field = ColorField::new(format!("{id}-field"), &theme)
                .color(cur_rgba)
                .format(format)
                .alpha(alpha)
                .w_full()
                .disabled(disabled)
                .on_change({
                    let apply_rgba = apply_rgba.clone();
                    move |next, window, cx| apply_rgba(next, window, cx)
                });
            sections.push(field.into_any_element());

            if !self.swatches.is_empty() {
                let selected_ix = self
                    .swatches
                    .iter()
                    .position(|sw| same_color_8bit(normalize_alpha(*sw, alpha), cur_rgba));

                let mut swatch_rows = div().flex().flex_col().gap(px(6.0));
                for (row_ix, chunk) in self.swatches.chunks(8).enumerate() {
                    let row_selected = selected_ix
                        .and_then(|ix| ix.checked_sub(row_ix * 8))
                        .filter(|&local| local < chunk.len());
                    let row_id = if row_ix == 0 {
                        format!("{id}-swatches")
                    } else {
                        format!("{id}-swatches-{row_ix}")
                    };
                    let mut row = SwatchRow::new(row_id, &theme, chunk.iter().copied())
                        .surface(panel_bg)
                        .selected(row_selected)
                        .focusable(focusable && !disabled);
                    if !disabled {
                        let apply_rgba = apply_rgba.clone();
                        let row_colors: Vec<Rgba> = chunk.to_vec();
                        row = row.on_select(move |ix, window, cx| {
                            if let Some(&picked) = row_colors.get(ix) {
                                apply_rgba(picked, window, cx);
                            }
                        });
                    }
                    swatch_rows = swatch_rows.child(row);
                }
                sections.push(
                    div()
                        .when(disabled, |d| d.opacity(DISABLED_OPACITY))
                        .child(swatch_rows)
                        .into_any_element(),
                );
            }

            let children: Vec<AnyElement> = sections
                .into_iter()
                .enumerate()
                .map(|(ix, section)| {
                    if let Some(t0) = section_stagger {
                        enter_with(section, Enter::Soft, None, ix, Stagger::MENU, Some(t0))
                            .into_any_element()
                    } else {
                        section
                    }
                })
                .collect();

            let body = div()
                .w(px(INNER_W))
                .flex()
                .flex_col()
                .gap(px(10.0))
                .children(children);

            if inline {
                let panel = div()
                    .id(el_id.clone())
                    .debug_selector({
                        let s = id.to_string();
                        move || s
                    })
                    .w(px(PANEL_W))
                    .flex_none()
                    .p(px(PANEL_PAD))
                    .rounded(px(Radius::MD))
                    .bg(c.surface_1)
                    .border_1()
                    .border_color(c.outline_soft)
                    .child(body);
                mark(panel, BoxKind::Region, format!("{id}-panel"), false).into_any_element()
            } else {
                mark(body, BoxKind::Region, format!("{id}-panel"), false).into_any_element()
            }
        };

        if inline {
            return build_panel(None);
        }

        let enabled = !disabled;
        let focus = (enabled && focusable).then(|| focus::handle(window, cx, &el_id));
        let press_st_entity = press_state(window, cx, &el_id);
        let press_st = *press_st_entity.read(cx);
        let squashing = is_squashing(press_st, enabled);

        let rest_bg = c.surface_3;
        let hover_bg = state_layer(c.text, rest_bg, Interaction::Hover);
        let press_bg = state_layer(c.text, rest_bg, Interaction::Press);
        let rim = Rgba { a: 0.22, ..c.text };

        let swatch_el = div().size(px(TRIGGER_SWATCH_SIZE)).flex_none().child(
            canvas(
                |_, _, _| {},
                move |bounds, (), window, _| {
                    if alpha && shown_swatch.a < 0.999 {
                        paint_checkerboard(window, bounds, TRIGGER_SWATCH_RADIUS, 5.0);
                    }
                    window.paint_quad(
                        fill(bounds, shown_swatch).corner_radii(px(TRIGGER_SWATCH_RADIUS)),
                    );
                    window.paint_quad(quad(
                        bounds,
                        Corners::all(px(TRIGGER_SWATCH_RADIUS)),
                        transparent_black(),
                        Edges::all(px(1.0)),
                        rim,
                        BorderStyle::Solid,
                    ));
                },
            )
            .size_full(),
        );

        let mut trigger_el = div()
            .id(el_id.clone())
            .block_mouse_except_scroll()
            .h(px(TRIGGER_H))
            .flex_none()
            .px(px(8.0))
            .pr(px(10.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .rounded(px(Radius::SM))
            .bg(rest_bg)
            .when(disabled, |d| d.opacity(DISABLED_OPACITY))
            .when(enabled, |d| {
                d.cursor_pointer()
                    .hover(move |s| s.bg(hover_bg))
                    .active(move |s| s.bg(press_bg))
                    .on_click({
                        let state_entity = state_entity.clone();
                        let on_open_change = on_open_change.clone();
                        move |_, window, cx| {
                            let next = !is_open;
                            if controlled_open.is_none() {
                                state_entity.update(cx, |s, _| s.open = next);
                                window.refresh();
                            }
                            if let Some(cb) = &on_open_change {
                                cb(next, window, cx);
                            }
                        }
                    })
            })
            .child(swatch_el)
            .when_some(self.label, |d, lbl| {
                d.child(
                    div()
                        .font_family(ty.ui_family)
                        .text_size(px(ty.ui_size_sm))
                        .text_color(c.muted)
                        .whitespace_nowrap()
                        .child(lbl),
                )
            })
            .children(rolling_el)
            .child(icon_rotated(
                Icon::ChevronDown,
                if is_open {
                    Rotation::Deg180
                } else {
                    Rotation::None
                },
                12.0,
                c.muted,
            ));

        trigger_el = mark(trigger_el, BoxKind::Widget, id.to_string(), false);
        let trigger = finalize_button(
            trigger_el,
            &el_id,
            focus,
            Radius::SM,
            ring,
            enabled,
            press_st_entity,
            press_st,
            squashing,
            window,
        );

        let panel_el = build_panel(entered_at);

        Popover::new(format!("{id}-popover"), &theme)
            .open(is_open)
            .placement(self.placement)
            .width(PANEL_W)
            .padding(PANEL_PAD)
            .on_dismiss({
                move |window, cx| {
                    if controlled_open.is_none() {
                        state_entity.update(cx, |s, _| s.open = false);
                        window.refresh();
                    }
                    if let Some(cb) = &on_open_change {
                        cb(false, window, cx);
                    }
                }
            })
            .trigger(trigger)
            .child(panel_el)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use gpui::{AnyElement, Context, Render, TestAppContext, div, px};
    use mk_theme::{Theme, rgb};

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::motion::testing as mtest;
    use crate::testing;

    type BuildHostFn = Box<dyn Fn(&mut Window, &mut Context<Host>) -> AnyElement>;

    struct Host {
        build: BuildHostFn,
    }

    impl Render for Host {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .w(px(520.0))
                .h(px(640.0))
                .p(px(24.0))
                .child((self.build)(window, cx))
        }
    }

    #[gpui::test]
    fn color_picker_opens_syncs_and_closes_on_escape_restoring_focus(cx: &mut TestAppContext) {
        let _clock = mtest::freeze_clock();
        let t = Theme::dark();
        let picked = Rc::new(Cell::new(rgb(0x00AAFF)));
        let pc = picked.clone();

        let (_h, vcx) = testing::open_window(cx, move |_, _| Host {
            build: Box::new(move |_, _| {
                let p2 = pc.clone();
                ColorPicker::new("cpk", &t)
                    .color(p2.get())
                    .label("Accent")
                    .on_change(move |next, w, _| {
                        p2.set(next);
                        w.refresh();
                    })
                    .into_any_element()
            }),
        });
        mtest::assert_idle(vcx);

        // Open via keyboard (`Tab` focuses trigger, `Enter` opens popover).
        testing::press(vcx, "tab");
        testing::press(vcx, "enter");
        mtest::settle(vcx);
        mtest::assert_idle(vcx);

        // Popover panel controls are mounted: click the 3rd default swatch (#EF4444).
        let sw_bounds = testing::bounds_of(vcx, "cpk-swatches");
        assert!(sw_bounds.is_none(), "individual swatches have indexed ids");
        let field_bounds = testing::bounds_of(vcx, "cpk-field");
        assert!(
            field_bounds.is_some(),
            "popover panel must render ColorField when open"
        );

        // Edit color via ColorField inside the open popover.
        testing::click_id(vcx, "cpk-field");
        testing::press(vcx, "ctrl-a");
        testing::type_text(vcx, "#ef4444");
        testing::press(vcx, "enter");
        vcx.run_until_parked();
        assert!(same_color_8bit(picked.get(), rgb(0xEF4444)));

        mtest::settle(vcx);
        mtest::assert_idle(vcx);

        // Escape closes the popover and restores focus to the trigger.
        testing::press(vcx, "escape");
        mtest::settle(vcx);
        mtest::assert_idle(vcx);

        // Pressing Enter again re-opens the popover (proving focus returned to the trigger).
        testing::press(vcx, "enter");
        mtest::settle(vcx);
        assert!(
            testing::bounds_of(vcx, "cpk-area").is_some(),
            "focus must return to trigger on Esc so Enter re-opens it"
        );
        mtest::assert_idle(vcx);
    }

    #[gpui::test]
    fn color_picker_preserves_hue_when_value_or_saturation_is_zero(cx: &mut TestAppContext) {
        let _clock = mtest::freeze_clock();
        let t = Theme::dark();
        let picked = Rc::new(Cell::new(rgb(0x000000)));
        let pc = picked.clone();

        let (_h, vcx) = testing::open_window(cx, move |_, _| Host {
            build: Box::new(move |_, _| {
                let p2 = pc.clone();
                ColorPicker::new("cpk-hue", &t)
                    .inline(true)
                    .color(p2.get())
                    .on_change(move |next, w, _| {
                        p2.set(next);
                        w.refresh();
                    })
                    .into_any_element()
            }),
        });
        mtest::assert_idle(vcx);

        // Tab to ColorArea, then Tab to Hue slider and move hue right (~180°).
        testing::press(vcx, "tab tab");
        for _ in 0..5 {
            testing::press(vcx, "shift-right");
        }
        // Color is still black (#000000), yet internal hue must be ~180° (cyan).
        assert!(same_color_8bit(picked.get(), rgb(0x000000)));

        // Shift-Tab back to ColorArea, increase saturation & brightness: must emerge as cyan, not red!
        testing::press(vcx, "shift-tab");
        for _ in 0..8 {
            testing::press(vcx, "shift-right shift-up");
        }
        let result = picked.get();
        assert!(
            result.b > result.r + 0.3 && result.g > result.r + 0.3,
            "expected cyan-range color preserving hue after v==0, got {result:?}"
        );

        mtest::settle(vcx);
        mtest::assert_idle(vcx);
    }

    #[gpui::test]
    fn color_picker_reduced_motion_and_controlled_open(cx: &mut TestAppContext) {
        let _clock = mtest::freeze_clock();
        let _reduced = mtest::reduced_motion_override(true);
        let t = Theme::light();
        let open_log = Rc::new(RefCell::new(Vec::<bool>::new()));
        let open_state = Rc::new(Cell::new(false));
        let ol = open_log.clone();
        let os = open_state;

        let (_h, vcx) = testing::open_window(cx, move |_, _| Host {
            build: Box::new(move |_, _| {
                let ol2 = ol.clone();
                let os2 = os.clone();
                ColorPicker::new("cpk-ctrl", &t)
                    .open(os2.get())
                    .alpha(true)
                    .format(ColorFormat::Rgb)
                    .on_open_change(move |next, w, _| {
                        ol2.borrow_mut().push(next);
                        os2.set(next);
                        w.refresh();
                    })
                    .into_any_element()
            }),
        });
        mtest::assert_idle(vcx);

        testing::click_id(vcx, "cpk-ctrl");
        assert_eq!(*open_log.borrow(), vec![true]);
        mtest::assert_idle(vcx);

        testing::press(vcx, "escape");
        vcx.run_until_parked();
        assert_eq!(*open_log.borrow(), vec![true, false]);
        mtest::assert_idle(vcx);
    }

    #[gpui::test]
    fn color_picker_disabled_and_layout_audit_all_modes(cx: &mut TestAppContext) {
        let _clock = mtest::freeze_clock();
        let t = Theme::dark();
        let open_hits = Rc::new(Cell::new(0usize));
        let oh = open_hits.clone();

        // 1. Trigger closed + disabled trigger + inline panel.
        let (_h, vcx) = testing::open_window(cx, move |_, _| Host {
            build: Box::new(move |_, _| {
                let oh2 = oh.clone();
                let root = div()
                    .w(px(460.0))
                    .p(px(24.0))
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .gap(px(12.0))
                            .child(
                                ColorPicker::new("cpk-closed", &t)
                                    .color(rgb(0x00AAFF))
                                    .label("Color"),
                            )
                            .child(
                                ColorPicker::new("cpk-disabled", &t)
                                    .color(rgb(0x7FCB8F))
                                    .disabled(true)
                                    .on_open_change(move |_, _, _| {
                                        oh2.set(oh2.get() + 1);
                                    }),
                            ),
                    )
                    .child(
                        ColorPicker::new("cpk-inline", &t)
                            .inline(true)
                            .alpha(true)
                            .color(Rgba {
                                r: 0.23,
                                g: 0.51,
                                b: 0.96,
                                a: 0.85,
                            })
                            .label("Inline"),
                    );
                mark(root, BoxKind::Region, "root", false).into_any_element()
            }),
        });

        let frame = measure(vcx, 520.0, 640.0);
        let mut bad = Vec::new();
        let at = |what: &str| what.to_string();
        check_texts(&at, &frame.texts, true, &mut bad);
        audit_scene(&at, &frame, "root", &["root"], &mut bad);
        assert!(
            bad.is_empty(),
            "layout audit (closed + inline) failed: {bad:?}"
        );
        mtest::assert_idle(vcx);

        testing::click_id(vcx, "cpk-disabled");
        assert_eq!(open_hits.get(), 0);
        mtest::assert_idle(vcx);

        // 2. Open popover layout audit.
        let (_h2, vcx2) = testing::open_window(cx, move |_, _| Host {
            build: Box::new(move |_, _| {
                let root = div()
                    .w(px(460.0))
                    .h(px(560.0))
                    .p(px(24.0))
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(
                        ColorPicker::new("cpk-open", &t)
                            .open(true)
                            .alpha(true)
                            .format(ColorFormat::Hsl)
                            .color(rgb(0x22C55E))
                            .label("Evento"),
                    );
                mark(root, BoxKind::Region, "root", false).into_any_element()
            }),
        });

        let frame2 = measure(vcx2, 520.0, 640.0);
        let mut bad2 = Vec::new();
        check_texts(&at, &frame2.texts, true, &mut bad2);
        audit_scene(&at, &frame2, "root", &["root"], &mut bad2);
        assert!(
            bad2.is_empty(),
            "layout audit (open popover) failed: {bad2:?}"
        );
        mtest::settle(vcx2);
        mtest::assert_idle(vcx2);
    }
}
