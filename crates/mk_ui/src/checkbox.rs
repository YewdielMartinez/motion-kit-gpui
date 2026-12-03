//! `Checkbox`, `RadioGroup`, and `RadioCards`: stateless selection controls (the caller owns the
//! value and re-renders from `on_change`).
//!
//! * [`Checkbox`]: 18 × 18 px box (`Radius::CHIP` = 6 px), 2 px `outline` border when unchecked,
//!   `accent` fill when checked or [`Checkbox::indeterminate`]. Checking draws the stroke in with
//!   [`DrawPath`] (`Tween<f32>`, 250 ms, `ease::SIGNATURE`) and swaps to `Icon::Check` once settled.
//! * [`RadioGroup`]: 18 × 18 px circular radios with a 2 px `outline` border when unchecked and an
//!   animated inner dot (`0 -> 8 px`, 250 ms, `ease::SIGNATURE`) on `accent` when checked. Every
//!   option is a Tab stop; `Space` / `Enter` activate and arrow keys move focus within the group.
//! * [`RadioCards`]: card-based radio group backed by [`SlideIndicator`] (`IndicatorMotion::SWATCH`,
//!   450 ms) painting `theme.selected_fill()` behind the cards (`Radius::MD` = 16 px).

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, ClickEvent, Div, ElementId, FocusHandle, FontWeight, IntoElement, MouseButton, RenderOnce,
    SharedString, Window, canvas, div, prelude::*, px,
};
use mk_icons::{Icon, icon};
use mk_theme::{Radius, Theme};

use crate::button::{finalize_button, is_squashing, press_state};
use crate::focus;
use crate::motion::{
    self, DISABLED_OPACITY, DrawPath, IndicatorMotion, Interaction, SlideIndicator, Tween,
    state_layer,
};
use crate::rows::{RADIO_CONTEXT, RadioNext, RadioPrev};

type BoolFn = Box<dyn Fn(bool, &mut Window, &mut App) + 'static>;
type IndexFn = Rc<dyn Fn(usize, &mut Window, &mut App) + 'static>;

const BOX_SIZE: f32 = 18.0;
const INDETERMINATE_W: f32 = 10.0;
const INDETERMINATE_H: f32 = 2.0;
const RADIO_DOT_SIZE: f32 = 8.0;

/// A labelled check box. The whole row (box + label) is the hit area and the focus target.
///
/// Supports an [`indeterminate`](Self::indeterminate) mixed state (a centered 10 × 2 px dash).
/// Checking animates the checkmark stroke over 250 ms (`ease::SIGNATURE`), snapping on first paint
/// and under [`reduced_motion`](crate::reduced_motion).
///
/// ```ignore
/// Checkbox::new("telemetry", &theme)
///     .label("Enviar diagnósticos")
///     .checked(true)
///     .on_change(|checked, _, cx| { /* store */ })
/// ```
#[derive(IntoElement)]
pub struct Checkbox {
    id: SharedString,
    theme: Theme,
    label: Option<SharedString>,
    checked: bool,
    indeterminate: bool,
    disabled: bool,
    focusable: bool,
    on_change: Option<BoolFn>,
}

impl Checkbox {
    pub fn new(id: impl Into<SharedString>, theme: &Theme) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            label: None,
            checked: false,
            indeterminate: false,
            disabled: false,
            focusable: true,
            on_change: None,
        }
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    /// Mixed / partially-selected state: fills the box with `accent` and draws a centered
    /// 10 × 2 px dash in `on_accent` instead of a checkmark. Takes visual precedence over `checked`.
    pub fn indeterminate(mut self, indeterminate: bool) -> Self {
        self.indeterminate = indeterminate;
        self
    }

    /// Dimmed (`DISABLED_OPACITY` = 0.38), inert and not focusable.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Keyboard focus (tab stop + ring); on by default.
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// Called with the *new* value when toggled.
    pub fn on_change(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Box::new(f));
        self
    }
}

impl RenderOnce for Checkbox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        crate::ensure_init(cx);
        let c = self.theme.colors;
        let ty = self.theme.typography;
        let checked = self.checked;
        let indeterminate = self.indeterminate;
        let active = checked || indeterminate;
        let show_check = checked && !indeterminate;

        let id = ElementId::from(self.id.clone());
        let interactive = !self.disabled && self.on_change.is_some();
        let focus = (interactive && self.focusable).then(|| focus::handle(window, cx, &id));

        // Snap on first paint; animate 0 -> 1 over 250 ms when checked or indeterminate activates.
        let anim_id =
            ElementId::NamedChild(Box::new(id.clone()), SharedString::new_static("ck-anim"));
        let anim = window.use_keyed_state(anim_id, cx, |_, _| {
            Tween::new(if show_check { 1.0_f32 } else { 0.0_f32 })
        });
        let check_progress = anim.update(cx, |tw, _| {
            if show_check {
                tw.to(1.0_f32, motion::duration::FAST, motion::ease::SIGNATURE);
            } else {
                tw.set(0.0_f32);
            }
            tw.tick(window)
        });

        let ind_anim_id = ElementId::NamedChild(
            Box::new(id.clone()),
            SharedString::new_static("ck-ind-anim"),
        );
        let ind_anim = window.use_keyed_state(ind_anim_id, cx, |_, _| {
            Tween::new(if indeterminate { 1.0_f32 } else { 0.0_f32 })
        });
        let dash_progress = ind_anim.update(cx, |tw, _| {
            if indeterminate {
                tw.to(1.0_f32, motion::duration::FAST, motion::ease::POP);
            } else {
                tw.set(0.0_f32);
            }
            tw.tick(window)
        });

        let row_bg = c.surface_1;
        let hover = state_layer(c.text, row_bg, Interaction::Hover);
        let press = state_layer(c.text, row_bg, Interaction::Press);

        let mark = div()
            .relative()
            .size(px(BOX_SIZE))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(Radius::CHIP))
            .when(active, |d| d.bg(c.accent))
            .when(!active, |d| {
                d.border_2()
                    .border_color(c.outline)
                    .bg(gpui::transparent_black())
            })
            .when(indeterminate && dash_progress > 0.0, |d| {
                let dash_w = (INDETERMINATE_W * dash_progress).max(0.0);
                let dash_h = (INDETERMINATE_H * dash_progress.clamp(0.0, 1.15)).max(0.0);
                d.child(
                    div()
                        .w(px(dash_w))
                        .h(px(dash_h))
                        .rounded(px(1.0))
                        .bg(c.on_accent),
                )
            })
            .when(show_check && check_progress >= 1.0, |d| {
                d.child(icon(Icon::Check, 14.0, c.on_accent))
            })
            .when(
                show_check && check_progress > 0.0 && check_progress < 1.0,
                |d| {
                    d.child(
                        div()
                            .absolute()
                            .top(px(0.0))
                            .left(px(0.0))
                            .size_full()
                            .child(
                                DrawPath::check(c.on_accent)
                                    .progress(check_progress)
                                    .width(px(2.0)),
                            ),
                    )
                },
            );

        let mut el = div()
            .id(id.clone())
            .occlude()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .p(px(2.0))
            .rounded(px(Radius::CONTROL))
            .font_family(ty.ui_family)
            .text_size(px(ty.ui_size_md))
            .text_color(c.text)
            .when(self.disabled, |d| d.opacity(DISABLED_OPACITY))
            .when(interactive, |d| {
                d.cursor_pointer()
                    .hover(move |s| s.bg(hover))
                    .active(move |s| s.bg(press))
            })
            .child(mark)
            .when_some(self.label, |d, l| d.child(div().min_w_0().child(l)));
        if let (true, Some(f)) = (interactive, self.on_change) {
            el = el.on_click(move |_: &ClickEvent, w, cx| f(!checked, w, cx));
        }
        // Size to the box + label even inside a stretching column (the ring hugs the row).
        el.style().align_self = Some(gpui::AlignSelf::FlexStart);
        focus::wire(el, focus, &id, Radius::CONTROL, self.theme.focus_ring())
    }
}

/// Shared 18 × 18 px radio indicator: 2 px `outline` ring when off, `accent` circle with an
/// animated `0 -> 8 px` inner dot in `on_accent` when on (`ease::POP`, snapping on first paint
/// and reduced motion).
fn radio_circle(id: &ElementId, on: bool, theme: &Theme, window: &mut Window, cx: &mut App) -> Div {
    let c = theme.colors;
    let anim_id = ElementId::NamedChild(Box::new(id.clone()), SharedString::new_static("rg-dot"));
    let anim = window.use_keyed_state(anim_id, cx, |_, _| {
        Tween::new(if on { RADIO_DOT_SIZE } else { 0.0_f32 })
    });
    let dot_size = anim.update(cx, |tw, _| {
        if on {
            tw.to(RADIO_DOT_SIZE, motion::duration::FAST, motion::ease::POP);
        } else {
            tw.to(0.0_f32, Duration::from_millis(180), motion::ease::CLOSE);
        }
        tw.tick(window)
    });
    div()
        .size(px(BOX_SIZE))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .when(on, |d| d.bg(c.accent))
        .when(!on, |d| {
            d.border_2()
                .border_color(c.outline)
                .bg(gpui::transparent_black())
        })
        .when(dot_size > 0.05, |d| {
            d.child(
                div()
                    .size(px(dot_size.max(0.0)))
                    .rounded_full()
                    .bg(c.on_accent),
            )
        })
}

/// Returns `(prev_handle, next_handle)` skipping disabled slots (`None`) and wrapping around.
fn neighbor_handles(
    handles: &[Option<FocusHandle>],
    ix: usize,
) -> (Option<FocusHandle>, Option<FocusHandle>) {
    let len = handles.len();
    if len <= 1 {
        return (None, None);
    }
    let prev = (1..len)
        .map(|d| (ix + len - d) % len)
        .find_map(|i| handles[i].clone());
    let next = (1..len)
        .map(|d| (ix + d) % len)
        .find_map(|i| handles[i].clone());
    (prev, next)
}

/// A group of mutually exclusive options drawn as round radios.
///
/// Every option is a Tab stop (`Space` / `Enter` activate, arrow keys move focus between options).
///
/// ```ignore
/// RadioGroup::new("density", &theme, ["Compacta", "Cómoda"]).selected(Some(1))
///     .on_change(|ix, _, cx| { /* store ix */ })
/// ```
#[derive(IntoElement)]
pub struct RadioGroup {
    id: SharedString,
    theme: Theme,
    options: Vec<SharedString>,
    selected: Option<usize>,
    horizontal: bool,
    disabled: bool,
    focusable: bool,
    on_change: Option<IndexFn>,
}

impl RadioGroup {
    pub fn new<S: Into<SharedString>>(
        id: impl Into<SharedString>,
        theme: &Theme,
        options: impl IntoIterator<Item = S>,
    ) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            options: options.into_iter().map(Into::into).collect(),
            selected: None,
            horizontal: false,
            disabled: false,
            focusable: true,
            on_change: None,
        }
    }

    pub fn selected(mut self, ix: Option<usize>) -> Self {
        self.selected = ix;
        self
    }

    /// Lay the options out in a row (default: a column).
    pub fn horizontal(mut self, horizontal: bool) -> Self {
        self.horizontal = horizontal;
        self
    }

    /// Dimmed (`DISABLED_OPACITY` = 0.38), inert and not focusable.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Keyboard focus: every radio is a tab stop; on by default.
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    pub fn on_change(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for RadioGroup {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        crate::ensure_init(cx);
        let c = self.theme.colors;
        let ty = self.theme.typography;
        let interactive = !self.disabled && self.on_change.is_some();
        let focusable = interactive && self.focusable;
        let (id, selected, on_change) = (self.id, self.selected, self.on_change);
        let row_bg = c.surface_1;
        let hover = state_layer(c.text, row_bg, Interaction::Hover);
        let press = state_layer(c.text, row_bg, Interaction::Press);

        let handles: Vec<Option<FocusHandle>> = (0..self.options.len())
            .map(|ix| {
                let row_id = ElementId::NamedInteger(id.clone(), ix as u64);
                focusable.then(|| focus::handle(window, cx, &row_id))
            })
            .collect();

        let items: Vec<_> = self
            .options
            .into_iter()
            .enumerate()
            .map(|(ix, label)| {
                let on = selected == Some(ix);
                let on_change = on_change.clone();
                let row_id = ElementId::NamedInteger(id.clone(), ix as u64);
                let focus = handles[ix].clone();
                let (prev_h, next_h) = if focusable {
                    neighbor_handles(&handles, ix)
                } else {
                    (None, None)
                };
                let dot = radio_circle(&row_id, on, &self.theme, window, cx);
                let ps_entity = press_state(window, cx, &row_id);
                let ps_val = *ps_entity.read(cx);
                let squashing = is_squashing(ps_val, interactive);
                let el = div()
                    .id(row_id.clone())
                    .occlude()
                    .when(squashing.is_some(), |d| d.size_full())
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .p(px(2.0))
                    .rounded(px(Radius::CONTROL))
                    .font_family(ty.ui_family)
                    .text_size(px(ty.ui_size_md))
                    .text_color(c.text)
                    .when(focusable, |d| d.key_context(RADIO_CONTEXT))
                    .when(self.disabled, |d| d.opacity(DISABLED_OPACITY))
                    .when(interactive, |d| {
                        d.cursor_pointer()
                            .hover(move |s| s.bg(hover))
                            .active(move |s| s.bg(press))
                    })
                    .when_some(prev_h, |d, h| {
                        d.on_action(move |_: &RadioPrev, window, _| window.focus(&h))
                    })
                    .when_some(next_h, |d, h| {
                        d.on_action(move |_: &RadioNext, window, _| window.focus(&h))
                    })
                    .child(dot)
                    .child(div().min_w_0().child(label))
                    .when(interactive, |d| {
                        d.on_click(move |_: &ClickEvent, w, cx| {
                            if let Some(f) = &on_change {
                                f(ix, w, cx);
                            }
                        })
                    });
                finalize_button(
                    el,
                    &row_id,
                    focus,
                    Radius::CONTROL,
                    self.theme.focus_ring(),
                    interactive,
                    ps_entity,
                    ps_val,
                    squashing,
                    window,
                )
            })
            .collect();
        div()
            .flex()
            .when(self.horizontal, |d| {
                d.flex_row().items_center().gap(px(16.0))
            })
            .when(!self.horizontal, |d| d.flex_col().gap(px(4.0)))
            .children(items)
    }
}

// ---------------------------------------------------------------------------------------------
// RadioCard + RadioCards
// ---------------------------------------------------------------------------------------------

/// One option card inside a [`RadioCards`] group.
///
/// ```
/// use mk_ui::{Icon, RadioCard};
///
/// let card = RadioCard::new("Equilibrado")
///     .description("El modo recomendado para uso diario")
///     .icon(Icon::Agents);
/// assert!(!card.disabled);
/// ```
#[derive(Clone, Debug)]
pub struct RadioCard {
    pub label: SharedString,
    pub description: Option<SharedString>,
    pub icon: Option<Icon>,
    pub disabled: bool,
}

impl RadioCard {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            description: None,
            icon: None,
            disabled: false,
        }
    }

    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl From<&str> for RadioCard {
    fn from(label: &str) -> Self {
        Self::new(label.to_string())
    }
}

impl From<String> for RadioCard {
    fn from(label: String) -> Self {
        Self::new(label)
    }
}

impl From<SharedString> for RadioCard {
    fn from(label: SharedString) -> Self {
        Self::new(label)
    }
}

/// A group of mutually exclusive radio cards with a sliding selection highlight
/// ([`SlideIndicator`], `SWATCH` over 450 ms, `selected_fill()` / `on_selected()`).
///
/// Unselected cards show a 1 px `outline_soft` border over the resting surface so the sliding
/// highlight remains visible across the entire travel path. Each enabled card is a Tab stop
/// (`Space` / `Enter` select, arrow keys move focus between enabled cards).
///
/// ```ignore
/// RadioCards::new(
///     "plan",
///     &theme,
///     [
///         RadioCard::new("Rápido").description("Respuestas cortas"),
///         RadioCard::new("Profundo").description("Más razonamiento"),
///     ],
/// )
/// .selected(Some(0))
/// .horizontal(true)
/// .on_change(|ix, _, cx| { /* store ix */ })
/// ```
#[derive(IntoElement)]
pub struct RadioCards {
    id: SharedString,
    theme: Theme,
    options: Vec<RadioCard>,
    selected: Option<usize>,
    horizontal: bool,
    disabled: bool,
    focusable: bool,
    on_change: Option<IndexFn>,
}

impl RadioCards {
    pub fn new<C: Into<RadioCard>>(
        id: impl Into<SharedString>,
        theme: &Theme,
        options: impl IntoIterator<Item = C>,
    ) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            options: options.into_iter().map(Into::into).collect(),
            selected: None,
            horizontal: false,
            disabled: false,
            focusable: true,
            on_change: None,
        }
    }

    pub fn selected(mut self, ix: Option<usize>) -> Self {
        self.selected = ix;
        self
    }

    /// Lay the cards out in a horizontal row (default: stacked column).
    pub fn horizontal(mut self, horizontal: bool) -> Self {
        self.horizontal = horizontal;
        self
    }

    /// Dimmed (`DISABLED_OPACITY` = 0.38), inert and not focusable.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Keyboard focus: every enabled card is a tab stop; on by default.
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    pub fn on_change(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for RadioCards {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        crate::ensure_init(cx);
        let c = self.theme.colors;
        let ty = self.theme.typography;
        let selected_fill = self.theme.selected_fill();
        let on_selected = self.theme.on_selected();
        let focus_ring = self.theme.focus_ring();

        let id = ElementId::from(self.id.clone());
        let ind_id = ElementId::NamedChild(Box::new(id), SharedString::new_static("rc-ind"));
        let indicator = window
            .use_keyed_state(ind_id, cx, |_, _| {
                SlideIndicator::with_motion(IndicatorMotion::SWATCH)
            })
            .read(cx)
            .clone();

        let valid_selected = self.selected.filter(|&ix| ix < self.options.len());
        indicator.truncate_items(self.options.len());
        indicator.select(valid_selected);
        #[cfg(test)]
        tests::record_indicator(&indicator);

        let has_handler = self.on_change.is_some();
        let handles: Vec<Option<FocusHandle>> = self
            .options
            .iter()
            .enumerate()
            .map(|(ix, card)| {
                let interactive = !self.disabled && !card.disabled && has_handler;
                let card_id = ElementId::NamedInteger(self.id.clone(), ix as u64);
                (interactive && self.focusable).then(|| focus::handle(window, cx, &card_id))
            })
            .collect();

        let rest_bg = c.surface_1;
        let hover = state_layer(c.text, rest_bg, Interaction::Hover);
        let press = state_layer(c.text, rest_bg, Interaction::Press);
        let horizontal = self.horizontal;
        let group_disabled = self.disabled;
        let on_change = self.on_change;

        let items: Vec<_> = self
            .options
            .into_iter()
            .enumerate()
            .map(|(ix, card)| {
                let on = valid_selected == Some(ix);
                let card_disabled = group_disabled || card.disabled;
                let interactive = !card_disabled && on_change.is_some();
                let card_id = ElementId::NamedInteger(self.id.clone(), ix as u64);
                let focus = handles[ix].clone();
                let (prev_h, next_h) = if focus.is_some() {
                    neighbor_handles(&handles, ix)
                } else {
                    (None, None)
                };

                let label_fg = if on { on_selected } else { c.text };
                let desc_fg = if on { on_selected } else { c.muted };
                let dot = radio_circle(&card_id, on, &self.theme, window, cx);
                let on_change = on_change.clone();
                let ps_entity = press_state(window, cx, &card_id);
                let ps_val = *ps_entity.read(cx);
                let squashing = is_squashing(ps_val, interactive);

                let inner_id =
                    ElementId::NamedChild(Box::new(card_id.clone()), "card-inner".into());
                let card_inner = div()
                    .id(inner_id)
                    .relative()
                    .when(squashing.is_some(), |d| d.size_full())
                    .when(squashing.is_none(), |d| d.w_full())
                    .rounded(px(Radius::MD))
                    .p(px(15.0))
                    .bg(gpui::transparent_black())
                    .flex()
                    .flex_row()
                    .items_start()
                    .gap(px(12.0))
                    .when(interactive && !on, |d| {
                        d.hover(move |s| s.bg(hover)).active(move |s| s.bg(press))
                    })
                    .when(!on, |d| {
                        // Paint the 1 px border as an overlay so `indicator.item(ix)` measures
                        // the full outer card box and aligns pixel-for-pixel with `selected_fill()`.
                        d.child(
                            div()
                                .absolute()
                                .top(px(0.0))
                                .left(px(0.0))
                                .size_full()
                                .rounded(px(Radius::MD))
                                .border_1()
                                .border_color(c.outline_soft),
                        )
                    })
                    .child(div().pt(px(1.0)).flex_none().child(dot))
                    .when_some(card.icon, |d, ic| {
                        d.child(
                            div()
                                .pt(px(2.0))
                                .flex_none()
                                .child(icon(ic, 16.0, label_fg)),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .min_w(px(0.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(label_fg)
                                    .child(card.label),
                            )
                            .when_some(card.description, |d, desc| {
                                d.child(
                                    div()
                                        .min_w(px(0.0))
                                        .text_size(px(ty.ui_size_sm))
                                        .text_color(desc_fg)
                                        .child(desc),
                                )
                            }),
                    );

                let card_body = if let Some(sz) = squashing {
                    motion::press_squash(card_inner, sz, ps_val.pressed_at).into_any_element()
                } else {
                    card_inner.into_any_element()
                };

                let ps_down = ps_entity.clone();
                let mut el = div()
                    .id(card_id.clone())
                    .relative()
                    .occlude()
                    .when(horizontal, |d| d.flex_grow().flex_shrink())
                    .when(!horizontal, |d| d.w_full())
                    .rounded(px(Radius::MD))
                    .when(focus.is_some(), |d| d.key_context(RADIO_CONTEXT))
                    .when(card_disabled, |d| d.opacity(DISABLED_OPACITY))
                    .when(interactive, |d| {
                        d.cursor_pointer()
                            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                ps_down.update(cx, |s, _| s.pressed_at = Some(motion::now()));
                                window.refresh();
                            })
                    })
                    .when_some(prev_h, |d, h| {
                        d.on_action(move |_: &RadioPrev, window, _| window.focus(&h))
                    })
                    .when_some(next_h, |d, h| {
                        d.on_action(move |_: &RadioNext, window, _| window.focus(&h))
                    })
                    .child(indicator.item(ix))
                    .child(card_body)
                    .when(interactive, |d| {
                        d.on_click(move |_: &ClickEvent, w, cx| {
                            if let Some(f) = &on_change {
                                f(ix, w, cx);
                            }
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

                focus::wire(el, focus, &card_id, Radius::MD, focus_ring)
            })
            .collect();

        div()
            .relative()
            .flex()
            .when(horizontal, |d| d.w_full().flex_row().gap(px(10.0)))
            .when(!horizontal, |d| d.w_full().flex_col().gap(px(8.0)))
            .font_family(ty.ui_family)
            .text_size(px(ty.ui_size_md))
            .child(indicator.layer(selected_fill, px(Radius::MD)))
            .children(items)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;
    use std::time::Duration;

    use gpui::{Context, Render, TestAppContext, Window, div, px};
    use mk_theme::Theme;

    use super::*;
    use crate::motion::testing::{
        self, FrameProbe, advance, freeze_clock, reduced_motion_override, render_frame,
    };
    use crate::testing::{bounds_of, click_id, open_window, press};

    const MS: fn(u64) -> Duration = Duration::from_millis;

    thread_local! {
        static LAST_CARD_INDICATOR: RefCell<Option<SlideIndicator>> = const { RefCell::new(None) };
    }

    pub(super) fn record_indicator(ind: &SlideIndicator) {
        LAST_CARD_INDICATOR.with(|slot| *slot.borrow_mut() = Some(ind.clone()));
    }

    fn last_indicator() -> SlideIndicator {
        LAST_CARD_INDICATOR
            .with(|slot| slot.borrow().clone())
            .expect("RadioCards indicator recorded")
    }

    struct CheckHost {
        theme: Theme,
        checked: bool,
        indeterminate: bool,
        disabled: bool,
        changes: Rc<Cell<u32>>,
    }

    impl Render for CheckHost {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let entity = cx.entity();
            let changes = self.changes.clone();
            div().w(px(320.0)).p(px(12.0)).child(
                Checkbox::new("ck-test", &self.theme)
                    .label("Enable feature")
                    .checked(self.checked)
                    .indeterminate(self.indeterminate)
                    .disabled(self.disabled)
                    .on_change(move |v, _, cx| {
                        changes.set(changes.get() + 1);
                        entity.update(cx, |this, cx| {
                            this.checked = v;
                            this.indeterminate = false;
                            cx.notify();
                        });
                    }),
            )
        }
    }

    #[gpui::test]
    fn checkbox_first_paint_snaps_and_idles(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        for (checked, indeterminate) in [(false, false), (true, false), (false, true)] {
            let probe = FrameProbe::start();
            let (_v, vcx) = open_window(cx, move |_, _| CheckHost {
                theme: Theme::dark(),
                checked,
                indeterminate,
                disabled: false,
                changes: Rc::new(Cell::new(0)),
            });
            probe.assert_none("first paint");
            testing::assert_idle(vcx);
        }
    }

    #[gpui::test]
    fn checkbox_toggle_animates_check_then_settles_to_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let changes = Rc::new(Cell::new(0));
        let (view, vcx) = open_window(cx, {
            let changes = changes.clone();
            move |_, _| CheckHost {
                theme: Theme::dark(),
                checked: false,
                indeterminate: false,
                disabled: false,
                changes,
            }
        });
        testing::assert_idle(vcx);

        let probe = FrameProbe::start();
        click_id(vcx, "ck-test");
        assert_eq!(changes.get(), 1);
        assert!(view.read_with(vcx, |v, _| v.checked));
        assert!(
            probe.requested() > 0,
            "checking animates the DrawPath checkmark"
        );

        advance(MS(120));
        render_frame(vcx);
        // Still mid-animation at 120 ms (duration is 250 ms).
        let mid_probe = FrameProbe::start();
        render_frame(vcx);
        assert!(mid_probe.requested() > 0);

        testing::settle(vcx);
        testing::assert_idle(vcx);

        // Unchecking snaps cleanly with zero frames at rest.
        click_id(vcx, "ck-test");
        assert!(!view.read_with(vcx, |v, _| v.checked));
        testing::assert_idle(vcx);
    }

    #[gpui::test]
    fn checkbox_reduced_motion_and_disabled(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let changes = Rc::new(Cell::new(0));
        let (view, vcx) = open_window(cx, {
            let changes = changes.clone();
            move |_, _| CheckHost {
                theme: Theme::light(),
                checked: false,
                indeterminate: true,
                disabled: false,
                changes,
            }
        });
        testing::assert_idle(vcx);

        let probe = FrameProbe::start();
        press(vcx, "tab space");
        assert_eq!(changes.get(), 1);
        assert!(view.read_with(vcx, |v, _| v.checked && !v.indeterminate));
        probe.assert_none("reduced motion skips checkmark animation");
        testing::assert_idle(vcx);

        // Disabled checkbox ignores clicks and cannot be focused.
        view.update(vcx, |v, cx| {
            v.disabled = true;
            cx.notify();
        });
        render_frame(vcx);
        click_id(vcx, "ck-test");
        assert_eq!(changes.get(), 1);
    }

    struct RadioHost {
        theme: Theme,
        selected: Option<usize>,
        disabled: bool,
    }

    impl Render for RadioHost {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let entity = cx.entity();
            div().w(px(360.0)).p(px(12.0)).child(
                RadioGroup::new("rg-test", &self.theme, ["One", "Two", "Three"])
                    .selected(self.selected)
                    .disabled(self.disabled)
                    .on_change(move |ix, _, cx| {
                        entity.update(cx, |this, cx| {
                            this.selected = Some(ix);
                            cx.notify();
                        });
                    }),
            )
        }
    }

    #[gpui::test]
    fn radio_group_animates_dot_then_settles_and_supports_arrows(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open_window(cx, |_, _| RadioHost {
            theme: Theme::dark(),
            selected: Some(0),
            disabled: false,
        });
        testing::assert_idle(vcx);

        let probe = FrameProbe::start();
        press(vcx, "tab down space");
        assert_eq!(view.read_with(vcx, |v, _| v.selected), Some(1));
        assert!(probe.requested() > 0, "inner dot animates 0 -> 8 px");

        testing::settle(vcx);
        testing::assert_idle(vcx);

        press(vcx, "up enter");
        assert_eq!(view.read_with(vcx, |v, _| v.selected), Some(0));
        testing::settle(vcx);
        testing::assert_idle(vcx);

        // Disabled ignores clicks.
        view.update(vcx, |v, cx| {
            v.disabled = true;
            cx.notify();
        });
        render_frame(vcx);
        click_id(vcx, "rg-test-2");
        assert_eq!(view.read_with(vcx, |v, _| v.selected), Some(0));
    }

    struct CardsHost {
        theme: Theme,
        selected: Option<usize>,
        horizontal: bool,
        disabled: bool,
        focusable: bool,
        card_disabled: bool,
    }

    impl Render for CardsHost {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let entity = cx.entity();
            div().w(px(540.0)).p(px(12.0)).child(
                RadioCards::new(
                    "rc-test",
                    &self.theme,
                    [
                        RadioCard::new("Fast")
                            .description("Short answers")
                            .icon(Icon::Terminal),
                        RadioCard::new("Balanced")
                            .description("Default mode")
                            .disabled(self.card_disabled),
                        RadioCard::new("Deep").description("More reasoning"),
                    ],
                )
                .selected(self.selected)
                .horizontal(self.horizontal)
                .disabled(self.disabled)
                .focusable(self.focusable)
                .on_change(move |ix, _, cx| {
                    entity.update(cx, |this, cx| {
                        this.selected = Some(ix);
                        cx.notify();
                    });
                }),
            )
        }
    }

    #[gpui::test]
    fn radio_cards_slide_indicator_travels_and_settles_to_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open_window(cx, |_, _| CardsHost {
            theme: Theme::dark(),
            selected: Some(0),
            horizontal: true,
            disabled: false,
            focusable: true,
            card_disabled: false,
        });
        testing::assert_idle(vcx);
        let ind = last_indicator();
        let card0 = bounds_of(vcx, "rc-test-0").expect("card 0 bounds");
        let card2 = bounds_of(vcx, "rc-test-2").expect("card 2 bounds");
        assert!(
            f32::from(card0.origin.x) < f32::from(card2.origin.x),
            "horizontal cards sit side by side: {card0:?} vs {card2:?}"
        );
        assert_eq!(ind.rect().expect("snapped on first paint").size, card0.size);

        let probe = FrameProbe::start();
        click_id(vcx, "rc-test-2");
        assert_eq!(view.read_with(vcx, |v, _| v.selected), Some(2));
        assert!(probe.requested() > 0, "SlideIndicator requests frames");
        assert!(ind.is_running());

        advance(MS(150));
        render_frame(vcx);
        let mid_x = f32::from(ind.rect().unwrap().origin.x);
        assert!(mid_x > 0.0, "indicator moved from card 0: {mid_x}");

        testing::settle(vcx);
        assert_eq!(ind.rect().unwrap().size, card2.size);
        testing::assert_idle(vcx);
    }

    #[gpui::test]
    fn radio_cards_reduced_motion_disabled_and_keyboard(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let (view, vcx) = open_window(cx, |_, _| CardsHost {
            theme: Theme::oled(),
            selected: Some(0),
            horizontal: false,
            disabled: false,
            focusable: true,
            card_disabled: true,
        });
        testing::assert_idle(vcx);

        // Card 1 is disabled: clicking it does nothing, and arrow-down skips from 0 to 2.
        click_id(vcx, "rc-test-1");
        assert_eq!(view.read_with(vcx, |v, _| v.selected), Some(0));

        let probe = FrameProbe::start();
        press(vcx, "tab down enter");
        assert_eq!(view.read_with(vcx, |v, _| v.selected), Some(2));
        probe.assert_none("reduced motion snaps SlideIndicator");
        testing::assert_idle(vcx);

        // Non-focusable skips keyboard activation while still responding to clicks.
        view.update(vcx, |v, cx| {
            v.focusable = false;
            cx.notify();
        });
        render_frame(vcx);
        press(vcx, "tab enter");
        assert_eq!(view.read_with(vcx, |v, _| v.selected), Some(2));
        click_id(vcx, "rc-test-0");
        assert_eq!(view.read_with(vcx, |v, _| v.selected), Some(0));

        // Whole-group disabled ignores clicks.
        view.update(vcx, |v, cx| {
            v.disabled = true;
            cx.notify();
        });
        render_frame(vcx);
        click_id(vcx, "rc-test-2");
        assert_eq!(view.read_with(vcx, |v, _| v.selected), Some(0));
    }

    #[gpui::test]
    fn checkbox_indeterminate_animates_with_pop_and_settles_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open_window(cx, |_, _| CheckHost {
            theme: Theme::dark(),
            checked: false,
            indeterminate: false,
            disabled: false,
            changes: Rc::new(Cell::new(0)),
        });
        testing::assert_idle(vcx);

        let probe = FrameProbe::start();
        view.update(vcx, |v, cx| {
            v.indeterminate = true;
            cx.notify();
        });
        render_frame(vcx);
        assert!(
            probe.requested() > 0,
            "indeterminate dash animates with POP"
        );

        testing::settle(vcx);
        testing::assert_idle(vcx);
    }

    #[gpui::test]
    fn radio_group_and_cards_press_squash_and_settle_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (_rg, vcx) = open_window(cx, |_, _| RadioHost {
            theme: Theme::dark(),
            selected: Some(0),
            disabled: false,
        });
        testing::assert_idle(vcx);

        let pos = bounds_of(vcx, "rg-test-1").unwrap().center();
        vcx.simulate_mouse_down(pos, MouseButton::Left, gpui::Modifiers::none());
        render_frame(vcx);
        advance(crate::motion::PRESS_DOWN);
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0, "radio row squashes on pointer press");
        vcx.simulate_mouse_up(pos, MouseButton::Left, gpui::Modifiers::none());
        testing::settle(vcx);
        testing::assert_idle(vcx);

        let (_rc, vcx2) = open_window(cx, |_, _| CardsHost {
            theme: Theme::dark(),
            selected: Some(0),
            horizontal: true,
            disabled: false,
            focusable: true,
            card_disabled: false,
        });
        testing::assert_idle(vcx2);
        let cpos = bounds_of(vcx2, "rc-test-2").unwrap().center();
        vcx2.simulate_mouse_down(cpos, MouseButton::Left, gpui::Modifiers::none());
        render_frame(vcx2);
        advance(crate::motion::PRESS_DOWN);
        let cprobe = FrameProbe::start();
        render_frame(vcx2);
        assert!(
            cprobe.requested() > 0,
            "radio card squashes on pointer press"
        );
        vcx2.simulate_mouse_up(cpos, MouseButton::Left, gpui::Modifiers::none());
        testing::settle(vcx2);
        testing::assert_idle(vcx2);
    }
}
