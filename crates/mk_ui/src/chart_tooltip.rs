//! `ChartTooltip`: elevated high-contrast tooltip card for charts with `Enter::Pop` (`250 ms`)
//! appearance, series swatches, delta percentages (`▲` / `▼`), share of total, optional total
//! row, and click/keyboard pinning (`Icon::Pin`).
//!
//! ```ignore
//! ChartTooltip::new("sales-tip", &theme, "Marzo", entries)
//!     .share(true)
//!     .pinned(pinned)
//!     .on_pin(|next, _, cx| { /* update pinned */ })
//! ```

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    App, Div, ElementId, FontWeight, IntoElement, KeyDownEvent, ParentElement, RenderOnce,
    SharedString, Size, StyleRefinement, Styled, Window, canvas, div, prelude::*, px, size,
};
use mk_icons::{Icon, icon};
use mk_theme::{Radius, Rgba, Theme};

use crate::focus;
use crate::layout_probe::{self, BoxKind};
use crate::motion::{
    self, Enter, Interaction, RollAlign, RollDirection, RollingText, Stagger, elevation,
    enter_sized, enter_with, state_layer,
};

/// Pop-in duration of [`ChartTooltip`] (`250 ms`, matching the web `chart-tooltip`).
pub const CHART_TOOLTIP_POP_DURATION: Duration = Duration::from_millis(250);

type FormatFn = Rc<dyn Fn(f32) -> SharedString + 'static>;
type PinFn = Rc<dyn Fn(bool, &mut Window, &mut App) + 'static>;
type DismissFn = Rc<dyn Fn(&mut Window, &mut App) + 'static>;

/// One series row displayed inside a [`ChartTooltip`].
#[derive(Clone, Debug, PartialEq)]
pub struct ChartTooltipEntry {
    pub name: SharedString,
    pub value: f32,
    pub previous: Option<f32>,
    pub color: Rgba,
}

impl ChartTooltipEntry {
    pub fn new(name: impl Into<SharedString>, value: f32, color: Rgba) -> Self {
        Self {
            name: name.into(),
            value,
            previous: None,
            color,
        }
    }

    pub fn previous(mut self, previous: Option<f32>) -> Self {
        self.previous = previous;
        self
    }
}

/// Direction of change compared to the previous point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeltaTrend {
    Up,
    Down,
    Flat,
}

struct TooltipAnimState {
    mounted: bool,
    was_pinned: bool,
    pin_pop_at: Option<Instant>,
    row_rolls: HashMap<SharedString, (f32, RollingText)>,
    total_roll: Option<(f32, RollingText)>,
    last_size: Rc<Cell<Option<Size<gpui::Pixels>>>>,
}

impl Default for TooltipAnimState {
    fn default() -> Self {
        Self {
            mounted: false,
            was_pinned: false,
            pin_pop_at: None,
            row_rolls: HashMap::new(),
            total_roll: None,
            last_size: Rc::new(Cell::new(None)),
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn sync_tooltip_roll(
    existing: Option<(f32, RollingText)>,
    mounted: bool,
    value: f32,
    text: &str,
    font_size: f32,
    ty: mk_theme::Typography,
    color: Rgba,
    window: &mut Window,
) -> ((f32, RollingText), gpui::AnyElement) {
    let (prev_val, base) = match existing {
        Some((p, r)) => (Some(p), r),
        None => (None, RollingText::new(text)),
    };
    let mut roll = base
        .font_family(ty.ui_family)
        .text_size(px(font_size))
        .line_height(px(18.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(color)
        .align(RollAlign::Right);
    match prev_val {
        Some(prev) if mounted && (prev - value).abs() > 1e-4 && !motion::reduced_motion() => {
            let dir = if value >= prev {
                RollDirection::Up
            } else {
                RollDirection::Down
            };
            roll.set_with(text, dir);
        }
        Some(prev) if (prev - value).abs() <= 1e-4 => {}
        _ => roll.jump_to(text),
    }
    let el = roll.element(window).into_any_element();
    ((value, roll), el)
}

/// Percentage change from `previous` to `value` (`((value - previous) / |previous|) * 100`).
///
/// Returns `None` when either number is non-finite or `previous` is `None` / zero.
///
/// ```
/// use mk_ui::chart_tooltip::compute_delta_pct;
///
/// assert_eq!(compute_delta_pct(112.5, Some(100.0)), Some(12.5));
/// assert_eq!(compute_delta_pct(96.0, Some(100.0)), Some(-4.0));
/// assert_eq!(compute_delta_pct(10.0, Some(0.0)), None);
/// ```
pub fn compute_delta_pct(value: f32, previous: Option<f32>) -> Option<f32> {
    let prev = previous?;
    if !value.is_finite() || !prev.is_finite() || prev == 0.0 {
        return None;
    }
    Some(((value - prev) / prev.abs()) * 100.0)
}

/// Formats the percentage change with `▲` / `▼` / `=` and its [`DeltaTrend`].
///
/// ```
/// use mk_ui::chart_tooltip::{DeltaTrend, format_delta};
///
/// let (trend, text) = format_delta(112.5, Some(100.0)).unwrap();
/// assert_eq!(trend, DeltaTrend::Up);
/// assert_eq!(text.as_ref(), "▲ +12.5%");
///
/// let (trend, text) = format_delta(96.0, Some(100.0)).unwrap();
/// assert_eq!(trend, DeltaTrend::Down);
/// assert_eq!(text.as_ref(), "▼ -4.0%");
/// ```
pub fn format_delta(value: f32, previous: Option<f32>) -> Option<(DeltaTrend, SharedString)> {
    let pct = compute_delta_pct(value, previous)?;
    if pct.abs() < 0.05 {
        Some((DeltaTrend::Flat, SharedString::new_static("= 0.0%")))
    } else if pct > 0.0 {
        Some((DeltaTrend::Up, SharedString::from(format!("▲ +{pct:.1}%"))))
    } else {
        Some((
            DeltaTrend::Down,
            SharedString::from(format!("▼ -{:.1}%", pct.abs())),
        ))
    }
}

/// Percentage share of `value` relative to `total`.
///
/// ```
/// use mk_ui::chart_tooltip::compute_share_pct;
///
/// assert_eq!(compute_share_pct(25.0, 100.0), Some(25.0));
/// assert_eq!(compute_share_pct(10.0, 0.0), None);
/// ```
pub fn compute_share_pct(value: f32, total: f32) -> Option<f32> {
    if !value.is_finite() || !total.is_finite() || total.abs() <= f32::EPSILON {
        return None;
    }
    Some((value / total) * 100.0)
}

/// Default compact numeric formatter (up to 2 decimals without trailing zeros).
pub fn default_format_value(v: f32) -> SharedString {
    if !v.is_finite() {
        return SharedString::new_static("—");
    }
    let rounded = (v * 100.0).round() / 100.0;
    let normalized = if rounded == 0.0 { 0.0 } else { rounded };
    if (normalized - normalized.round()).abs() < 1e-4 {
        SharedString::from(format!("{normalized:.0}"))
    } else if ((normalized * 10.0) - (normalized * 10.0).round()).abs() < 1e-3 {
        SharedString::from(format!("{normalized:.1}"))
    } else {
        SharedString::from(format!("{normalized:.2}"))
    }
}

fn format_num_with(format_value: &Option<FormatFn>, v: f32) -> SharedString {
    if !v.is_finite() {
        return SharedString::new_static("—");
    }
    match format_value {
        Some(f) => f(v),
        None => default_format_value(v),
    }
}

/// Elevated tooltip card showing multi-series values, delta percentages, shares, and pin state.
#[derive(IntoElement)]
pub struct ChartTooltip {
    base: Div,
    id: ElementId,
    theme: Theme,
    label: SharedString,
    entries: Vec<ChartTooltipEntry>,
    pinned: bool,
    show_delta: bool,
    show_share: bool,
    show_total: Option<bool>,
    sort_desc: bool,
    format_value: Option<FormatFn>,
    appeared_at: Option<Instant>,
    focusable: bool,
    disabled: bool,
    on_pin: Option<PinFn>,
    on_dismiss: Option<DismissFn>,
}

impl ChartTooltip {
    pub fn new(
        id: impl Into<ElementId>,
        theme: &Theme,
        label: impl Into<SharedString>,
        entries: Vec<ChartTooltipEntry>,
    ) -> Self {
        Self {
            base: div().flex().flex_col().min_w(px(184.0)),
            id: id.into(),
            theme: *theme,
            label: label.into(),
            entries,
            pinned: false,
            show_delta: true,
            show_share: false,
            show_total: None,
            sort_desc: false,
            format_value: None,
            appeared_at: None,
            focusable: true,
            disabled: false,
            on_pin: None,
            on_dismiss: None,
        }
    }

    pub fn pinned(mut self, pinned: bool) -> Self {
        self.pinned = pinned;
        self
    }

    pub fn delta(mut self, show: bool) -> Self {
        self.show_delta = show;
        self
    }

    pub fn share(mut self, show: bool) -> Self {
        self.show_share = show;
        self
    }

    pub fn total(mut self, show: bool) -> Self {
        self.show_total = Some(show);
        self
    }

    pub fn sort(mut self, sort: bool) -> Self {
        self.sort_desc = sort;
        self
    }

    pub fn format(mut self, f: impl Fn(f32) -> SharedString + 'static) -> Self {
        self.format_value = Some(Rc::new(f));
        self
    }

    pub fn appeared_at(mut self, at: Option<Instant>) -> Self {
        self.appeared_at = at;
        self
    }

    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_pin(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_pin = Some(Rc::new(f));
        self
    }

    pub fn on_dismiss(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_dismiss = Some(Rc::new(f));
        self
    }
}

impl Styled for ChartTooltip {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl RenderOnce for ChartTooltip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = self.theme;
        let c = t.colors;
        let ty = t.typography;
        let enabled = !self.disabled;

        let total: f32 = self
            .entries
            .iter()
            .filter_map(|e| e.value.is_finite().then_some(e.value))
            .sum();
        let show_total = self.show_total.unwrap_or(self.entries.len() > 1);
        let format_value = self.format_value;
        let show_delta = self.show_delta;
        let show_share = self.show_share;

        let mut ordered = self.entries;
        if self.sort_desc {
            ordered.sort_by(|a, b| {
                let va = if a.value.is_finite() {
                    a.value
                } else {
                    f32::NEG_INFINITY
                };
                let vb = if b.value.is_finite() {
                    b.value
                } else {
                    f32::NEG_INFINITY
                };
                vb.total_cmp(&va)
            });
        }

        let id = self.id;
        let anim_entity = window.use_keyed_state(
            ElementId::NamedChild(Box::new(id.clone()), SharedString::new_static("tip-anim")),
            cx,
            |_, _| TooltipAnimState::default(),
        );
        let (pin_pop_at, row_value_els, total_value_el, size_cell) =
            anim_entity.update(cx, |anim, _| {
                let at = motion::now();
                let was_mounted = anim.mounted;
                if !anim.mounted {
                    anim.mounted = true;
                    anim.was_pinned = self.pinned;
                    anim.pin_pop_at = None;
                } else if self.pinned && !anim.was_pinned {
                    anim.was_pinned = true;
                    anim.pin_pop_at = if motion::reduced_motion() {
                        None
                    } else {
                        Some(at)
                    };
                } else if !self.pinned {
                    anim.was_pinned = false;
                    anim.pin_pop_at = None;
                } else if let Some(started) = anim.pin_pop_at
                    && (motion::reduced_motion()
                        || at.saturating_duration_since(started) >= Enter::Pop.duration())
                {
                    anim.pin_pop_at = None;
                }

                let mut next_rows = HashMap::with_capacity(ordered.len());
                let mut els = Vec::with_capacity(ordered.len());
                for entry in &ordered {
                    let text = format_num_with(&format_value, entry.value);
                    let prev = anim.row_rolls.remove(&entry.name);
                    let (pair, el) = sync_tooltip_roll(
                        prev,
                        was_mounted,
                        entry.value,
                        text.as_ref(),
                        ty.ui_size_sm,
                        ty,
                        c.text,
                        window,
                    );
                    next_rows.insert(entry.name.clone(), pair);
                    els.push(el);
                }
                anim.row_rolls = next_rows;

                let total_el = if show_total {
                    let total_text = format_num_with(&format_value, total);
                    let prev_total = anim.total_roll.take();
                    let (pair, el) = sync_tooltip_roll(
                        prev_total,
                        was_mounted,
                        total,
                        total_text.as_ref(),
                        ty.ui_size_sm,
                        ty,
                        c.text,
                        window,
                    );
                    anim.total_roll = Some(pair);
                    Some(el)
                } else {
                    anim.total_roll = None;
                    None
                };

                (anim.pin_pop_at, els, total_el, anim.last_size.clone())
            });

        let pin_color = if self.pinned {
            c.accent
        } else {
            Rgba {
                a: c.muted.a * 0.65,
                ..c.muted
            }
        };

        let pin_badge = (self.pinned || self.on_pin.is_some()).then(|| {
            let badge = div()
                .flex_none()
                .flex()
                .flex_row()
                .items_center()
                .justify_center()
                .gap(px(4.0))
                .px(px(5.0))
                .py(px(2.0))
                .rounded(px(Radius::CHIP))
                .when(self.pinned, |d| d.bg(t.selected_fill()))
                .child(icon(Icon::Pin, 12.0, pin_color));
            if let Some(pop_at) = pin_pop_at {
                enter_sized(
                    badge.size_full(),
                    Enter::Pop,
                    size(px(22.0), px(16.0)),
                    0,
                    Some(pop_at),
                )
            } else {
                badge
            }
        });

        let header = div()
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .child(
                div()
                    .flex_none()
                    .text_size(px(ty.ui_size_md))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(c.text)
                    .whitespace_nowrap()
                    .child(self.label.clone()),
            )
            .children(pin_badge);

        let rows = ordered
            .into_iter()
            .zip(row_value_els)
            .map(|(entry, value_el)| {
                let delta = if show_delta {
                    format_delta(entry.value, entry.previous)
                } else {
                    None
                };
                let share = if show_share {
                    compute_share_pct(entry.value, total)
                        .map(|pct| SharedString::from(format!("{pct:.1}% del total")))
                } else {
                    None
                };

                let meta_row = (delta.is_some() || share.is_some()).then(|| {
                    let delta_el = delta.map(|(trend, text)| {
                        let color = match trend {
                            DeltaTrend::Up => c.success,
                            DeltaTrend::Down => c.error,
                            DeltaTrend::Flat => c.muted,
                        };
                        div()
                            .text_size(px(ty.ui_size_xs))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(color)
                            .whitespace_nowrap()
                            .child(text)
                    });
                    let sep_el = (delta_el.is_some() && share.is_some()).then(|| {
                        div()
                            .text_size(px(ty.ui_size_xs))
                            .text_color(c.muted)
                            .whitespace_nowrap()
                            .child("·")
                    });
                    let share_el = share.map(|text| {
                        div()
                            .text_size(px(ty.ui_size_xs))
                            .text_color(c.muted)
                            .whitespace_nowrap()
                            .child(text)
                    });

                    div()
                        .pl(px(14.0))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(4.0))
                        .children(delta_el)
                        .children(sep_el)
                        .children(share_el)
                });

                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .size(px(8.0))
                                            .rounded_full()
                                            .bg(entry.color)
                                            .flex_none(),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(ty.ui_size_sm))
                                            .text_color(c.text)
                                            .whitespace_nowrap()
                                            .child(entry.name),
                                    ),
                            )
                            .child(div().flex_none().whitespace_nowrap().child(value_el)),
                    )
                    .children(meta_row)
            });

        let total_row = total_value_el.map(|total_el| {
            div()
                .w_full()
                .pt(px(6.0))
                .border_t_1()
                .border_color(c.outline_soft)
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .text_size(px(ty.ui_size_sm))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(c.muted)
                        .whitespace_nowrap()
                        .child("Total"),
                )
                .child(div().flex_none().whitespace_nowrap().child(total_el))
        });

        let focus = (enabled && self.focusable).then(|| focus::handle(window, cx, &id));
        let hover_bg = state_layer(c.text, c.surface_3, Interaction::Hover);
        let press_bg = state_layer(c.text, c.surface_3, Interaction::Press);
        let interactive = enabled && (self.on_pin.is_some() || self.on_dismiss.is_some());

        let mut card = self
            .base
            .id(id.clone())
            .relative()
            .font_family(ty.ui_family)
            .px(px(12.0))
            .py(px(10.0))
            .rounded(px(Radius::SM))
            .bg(c.surface_3)
            .border_1()
            .border_color(c.outline_soft)
            .shadow(elevation::shadow(&t))
            .gap(px(6.0))
            .when(self.disabled, |d| d.opacity(crate::DISABLED_OPACITY))
            .when(interactive, |d| {
                d.cursor_pointer()
                    .hover(move |s| s.bg(hover_bg))
                    .active(move |s| s.bg(press_bg))
            })
            .child(header)
            .child(div().w_full().flex().flex_col().gap(px(5.0)).children(rows))
            .children(total_row);

        if enabled {
            let pinned = self.pinned;
            let on_pin_click = self.on_pin.clone();
            if let Some(cb) = on_pin_click {
                card = card.on_click(move |_, window, cx| {
                    cb(!pinned, window, cx);
                });
            }

            let on_pin_key = self.on_pin;
            let on_dismiss = self.on_dismiss;
            if on_pin_key.is_some() || on_dismiss.is_some() {
                card = card.on_key_down(move |ev: &KeyDownEvent, window, cx| {
                    let m = ev.keystroke.modifiers;
                    if m.control || m.alt || m.platform || m.function {
                        return;
                    }
                    if ev.keystroke.key.as_str() == "escape" {
                        cx.stop_propagation();
                        if pinned {
                            if let Some(cb) = &on_pin_key {
                                cb(false, window, cx);
                            }
                        } else if let Some(cb) = &on_dismiss {
                            cb(window, cx);
                        }
                    }
                });
            }
        }

        let size_writer = size_cell.clone();
        let card = card.child(
            canvas(
                move |bounds, _, _| {
                    size_writer.set(Some(bounds.size));
                },
                |_, (), _, _| {},
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        );
        let card = layout_probe::mark(card, BoxKind::Widget, id.to_string(), false);
        let wired = focus::wire(card, focus, &id, Radius::SM, t.focus_ring());
        let timing = Stagger::new(CHART_TOOLTIP_POP_DURATION, Duration::ZERO, Duration::ZERO);
        let last_size = size_cell.get();
        enter_with(wired, Enter::Pop, last_size, 0, timing, self.appeared_at)
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Context, Render, TestAppContext};
    use mk_theme::Theme;
    use std::cell::Cell;

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::layout_probe::{self, BoxKind};
    use crate::motion;
    use crate::motion::testing::{advance, assert_idle, freeze_clock, reduced_motion_override};
    use crate::testing::{click_id, open_window, press};

    #[test]
    fn delta_and_share_math() {
        assert_eq!(compute_delta_pct(112.5, Some(100.0)), Some(12.5));
        assert_eq!(compute_delta_pct(96.0, Some(100.0)), Some(-4.0));
        assert_eq!(compute_delta_pct(50.0, None), None);
        assert_eq!(compute_delta_pct(50.0, Some(0.0)), None);
        assert_eq!(compute_delta_pct(f32::NAN, Some(10.0)), None);

        assert_eq!(
            format_delta(112.5, Some(100.0)),
            Some((DeltaTrend::Up, SharedString::new_static("▲ +12.5%")))
        );
        assert_eq!(
            format_delta(96.0, Some(100.0)),
            Some((DeltaTrend::Down, SharedString::new_static("▼ -4.0%")))
        );
        assert_eq!(
            format_delta(100.01, Some(100.0)),
            Some((DeltaTrend::Flat, SharedString::new_static("= 0.0%")))
        );

        assert_eq!(compute_share_pct(30.0, 120.0), Some(25.0));
        assert_eq!(compute_share_pct(30.0, 0.0), None);
        assert_eq!(default_format_value(12.0).as_ref(), "12");
        assert_eq!(default_format_value(12.5).as_ref(), "12.5");
        assert_eq!(default_format_value(12.34).as_ref(), "12.34");
        assert_eq!(default_format_value(f32::NAN).as_ref(), "—");
    }

    struct TooltipHarness {
        pinned: Rc<Cell<bool>>,
        appeared_at: Option<Instant>,
    }

    impl Render for TooltipHarness {
        fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let t = Theme::dark();
            let c = t.colors;
            let entries = vec![
                ChartTooltipEntry::new("Ingresos", 150.0, c.accent).previous(Some(120.0)),
                ChartTooltipEntry::new("Gastos", 96.0, c.error).previous(Some(100.0)),
            ];
            let pinned_flag = self.pinned.clone();
            let view = cx.entity();

            let root = div().size_full().p(px(16.0)).bg(c.bg).child(
                ChartTooltip::new("ctt-test", &t, "Marzo", entries)
                    .pinned(self.pinned.get())
                    .share(true)
                    .appeared_at(self.appeared_at)
                    .on_pin(move |next, _, cx| {
                        pinned_flag.set(next);
                        view.update(cx, |_, cx| cx.notify());
                    }),
            );
            layout_probe::mark(root, BoxKind::Region, "root", false)
        }
    }

    #[gpui::test]
    fn click_and_keyboard_toggle_pin(cx: &mut TestAppContext) {
        let pinned = Rc::new(Cell::new(false));
        let pinned_ref = pinned.clone();
        let (_, vcx) = open_window(cx, move |_, _| TooltipHarness {
            pinned: pinned_ref,
            appeared_at: None,
        });

        click_id(vcx, "ctt-test");
        assert!(pinned.get(), "click must pin tooltip");

        press(vcx, "tab enter");
        assert!(!pinned.get(), "Enter on focused tooltip must unpin");

        press(vcx, "space");
        assert!(pinned.get(), "Space on focused tooltip must pin");

        press(vcx, "escape");
        assert!(!pinned.get(), "Escape must unpin");
    }

    #[gpui::test]
    fn tooltip_settles_idle_and_honors_reduced_motion(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let t0 = motion::now();
        let (_, vcx) = open_window(cx, move |_, _| TooltipHarness {
            pinned: Rc::new(Cell::new(true)),
            appeared_at: Some(t0),
        });

        advance(Duration::from_millis(300));
        assert_idle(vcx);

        let _r2 = reduced_motion_override(true);
        let t1 = motion::now();
        let (_, vcx2) = open_window(cx, move |_, _| TooltipHarness {
            pinned: Rc::new(Cell::new(true)),
            appeared_at: Some(t1),
        });
        assert_idle(vcx2);
    }

    #[gpui::test]
    fn tooltip_passes_layout_audit(cx: &mut TestAppContext) {
        let (_, vcx) = open_window(cx, |_, _| TooltipHarness {
            pinned: Rc::new(Cell::new(true)),
            appeared_at: None,
        });
        for width in [360.0_f32, 720.0] {
            let frame = measure(vcx, width, 420.0);
            let mut bad = Vec::new();
            let at = |msg: &str| format!("width {width}: {msg}");
            check_texts(&at, &frame.texts, true, &mut bad);
            audit_scene(&at, &frame, "root", &[], &mut bad);
            assert!(bad.is_empty(), "layout audit failed: {bad:#?}");
        }
    }

    #[gpui::test]
    fn tooltip_value_rolls_and_pin_pops_then_idles(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        struct DynamicTip {
            val: f32,
            pinned: bool,
        }
        impl Render for DynamicTip {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let t = Theme::dark();
                ChartTooltip::new(
                    "dyn-tip",
                    &t,
                    "Abril",
                    vec![ChartTooltipEntry::new("Ventas", self.val, t.colors.accent)],
                )
                .pinned(self.pinned)
            }
        }

        let (view, vcx) = open_window(cx, |_, _| DynamicTip {
            val: 120.0,
            pinned: false,
        });
        assert_idle(vcx);

        let probe = crate::motion::testing::FrameProbe::start();
        view.update(vcx, |h, cx| {
            h.val = 185.0;
            h.pinned = true;
            cx.notify();
        });
        crate::motion::testing::render_frame(vcx);
        assert!(
            probe.requested() > 0,
            "value change + pin should animate RollingText and Enter::Pop"
        );
        crate::motion::testing::settle(vcx);
        assert_idle(vcx);
    }
}
