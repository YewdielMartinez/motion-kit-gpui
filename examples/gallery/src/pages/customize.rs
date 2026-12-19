//! Reusable "Personalizar" panel of the gallery: a card with a header (a tune glyph, the title,
//! the live count and a reset slot) and a responsive grid of `label + control` rows.
//!
//! It is generic on purpose (`chat-background` uses it now; the `chat` page can too): the caller
//! owns every control and its state and only asks this module for the layout and the row shapes the
//! web documentation uses (`apps/playground/src/components/CustomizePanel.astro`,
//! `apps/playground/src/styles/docs.css:838-1000`).
//!
//! ```ignore
//! let rows = vec![
//!     customize::select_row(p, "variant", changed, variant_select),
//!     customize::slider_row(p, "energy", changed, slider, format!("{energy:.2}")),
//!     customize::toggle_row(p, "grain", changed, toggle),
//!     customize::color_row(p, "color1", changed, color_field),
//!     customize::text_row(p, "colors", changed, text_field),
//! ];
//! customize::panel(p, rows.len(), reset_button, rows)
//! ```

use gpui::{AnyElement, FontWeight, IntoElement, Rgba, SharedString, div, prelude::*, px};
use mk_ui::{Icon, icon};

use crate::pages::P;

/// Large gap between two rows of the grid (`docs.css:906`).
const GRID_GAP: f32 = 8.0;
const ROW_PAD_LEFT: f32 = 14.0;
const ROW_PAD_RIGHT: f32 = 10.0;
const ROW_GAP: f32 = 12.0;
/// `grid-template-columns: minmax(96px, 0.8fr) minmax(0, 1.4fr)` (`docs.css:926`): the label is
/// fixed so the mono prop names never squeeze the control, and long ones ellipsize.
const LABEL_WIDTH: f32 = 126.0;
/// `min-height: 52px` (`docs.css:920`).
const ROW_MIN_HEIGHT: f32 = 52.0;
/// Horizontal padding of the card (`docs.css:839`, `16px clamp(14px, 2.4vw, 22px) 18px`).
const CARD_PAD_X: f32 = 22.0;

/// Two columns when the page column is wide enough. The web uses
/// `repeat(auto-fill, minmax(min(100%, 300px), 1fr))`; the gallery page column is at most 1000 px,
/// so this yields the two columns of the reference screenshot and never squeezes a control.
pub fn columns(p: &P) -> usize {
    // The card owns one 1 px border per side; take it out so two rows plus the grid gap fit.
    let inner = (p.width - CARD_PAD_X * 2.0 - 2.0).max(260.0);
    if inner >= 740.0 { 2 } else { 1 }
}

/// Width of one row inside the grid, with a small slack so flex wrapping never pushes a row to the
/// next line because of DPI rounding.
pub fn row_width(p: &P) -> f32 {
    let inner = (p.width - CARD_PAD_X * 2.0 - 2.0).max(260.0);
    if columns(p) == 2 {
        ((inner - GRID_GAP) / 2.0 - 1.0).max(200.0)
    } else {
        inner
    }
}

/// Width left for a row's control (inside the row's paddings and after the label column).
pub fn control_width(p: &P) -> f32 {
    (row_width(p) - ROW_PAD_LEFT - ROW_PAD_RIGHT - ROW_GAP - LABEL_WIDTH).max(120.0)
}

/// A slider long enough for the row it lives in, leaving room for its value chip.
pub fn slider_width(p: &P) -> f32 {
    (control_width(p) - 62.0).clamp(120.0, 460.0)
}

/// The whole panel card: header (tune glyph, title, meta and the reset slot) plus the row grid.
/// `live` is the number of controls (the web's "N ajustes en vivo").
pub fn panel(p: &P, live: usize, reset: AnyElement, rows: Vec<AnyElement>) -> AnyElement {
    let c = p.t.colors;
    let es = p.tr("es", "en") == "es";
    let meta: SharedString = if es {
        format!("{live} ajustes en vivo · todo el API")
    } else {
        format!("{live} live settings · the whole API")
    }
    .into();

    let header = div()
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
                .gap(px(10.0))
                .min_w_0()
                .child(
                    div()
                        .size(px(32.0))
                        .flex_none()
                        .rounded_full()
                        .bg(c.surface_3)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon(Icon::Tune, 16.0, c.text)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(14.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .whitespace_nowrap()
                                .child(p.tr("Personalizar", "Customize")),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .text_size(px(11.5))
                                .text_color(c.muted)
                                .truncate()
                                .child(meta),
                        ),
                ),
        )
        .child(div().flex_none().child(reset));

    let width = row_width(p);
    let mut grid = div().flex().flex_row().flex_wrap().gap(px(GRID_GAP));
    for row in rows {
        grid = grid.child(div().w(px(width)).flex_none().child(row));
    }

    div()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .pt(px(16.0))
        .px(px(CARD_PAD_X))
        .pb(px(18.0))
        .rounded(px(16.0))
        .bg(c.surface_1)
        .border_1()
        .border_color(c.outline_soft)
        .child(header)
        .child(grid)
        .into_any_element()
}

/// A base row: the mono label with its "changed" dot and a control that fills the rest.
pub fn row(p: &P, name: &'static str, changed: bool, control: impl IntoElement) -> AnyElement {
    let c = p.t.colors;
    // `border-color: color-mix(in srgb, var(--mk-outline-soft) 70%, transparent)`; a changed row
    // uses the full `--mk-outline` (`docs.css:930-933`).
    let border = if changed {
        c.outline
    } else {
        Rgba {
            a: c.outline_soft.a * 0.7,
            ..c.outline_soft
        }
    };
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(ROW_GAP))
        .min_h(px(ROW_MIN_HEIGHT))
        .py(px(8.0))
        .pl(px(ROW_PAD_LEFT))
        .pr(px(ROW_PAD_RIGHT))
        .rounded(px(16.0))
        .bg(c.bg)
        .border_1()
        .border_color(border)
        .child(
            div()
                .w(px(LABEL_WIDTH))
                .flex_none()
                .min_w_0()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(7.0))
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .truncate()
                        .font_family(p.t.typography.mono_family)
                        .text_size(px(11.5))
                        .text_color(c.text)
                        .child(name),
                )
                .child(
                    div()
                        .size(px(6.0))
                        .flex_none()
                        .rounded_full()
                        .bg(c.accent)
                        .when(!changed, |d| d.opacity(0.0)),
                ),
        )
        .child(div().flex_1().min_w_0().child(control))
        .into_any_element()
}

/// A row whose control is a select.
pub fn select_row(
    p: &P,
    name: &'static str,
    changed: bool,
    control: impl IntoElement,
) -> AnyElement {
    row(p, name, changed, control)
}

/// A row whose control is a range slider plus its value, both on one line
/// (`docs.css:978-986`: `grid-template-columns: minmax(0, 1fr) auto`, mono output on the right).
pub fn slider_row(
    p: &P,
    name: &'static str,
    changed: bool,
    slider: impl IntoElement,
    value: impl Into<SharedString>,
) -> AnyElement {
    let control = div()
        .w_full()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(10.0))
        .child(slider)
        .child(value_text(p, value));
    row(p, name, changed, control)
}

/// A row whose control is a toggle, right aligned (the web puts the switch at the end of the row).
pub fn toggle_row(
    p: &P,
    name: &'static str,
    changed: bool,
    toggle: impl IntoElement,
) -> AnyElement {
    row(
        p,
        name,
        changed,
        div()
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .justify_end()
            .child(toggle),
    )
}

/// A row whose control is a colour field that fills the control column.
pub fn color_row(p: &P, name: &'static str, changed: bool, field: impl IntoElement) -> AnyElement {
    row(p, name, changed, div().w_full().child(field))
}

/// A row whose control is a text field that fills the control column.
pub fn text_row(p: &P, name: &'static str, changed: bool, field: impl IntoElement) -> AnyElement {
    row(p, name, changed, div().w_full().child(field))
}

/// The muted mono value of a range (`min-width: 52px`, right aligned,
/// `docs.css:980-986`).
pub fn value_text(p: &P, text: impl Into<SharedString>) -> AnyElement {
    div()
        .min_w(px(52.0))
        .flex_none()
        .text_right()
        .font_family(p.t.typography.mono_family)
        .text_size(px(11.5))
        .text_color(p.t.colors.muted)
        .whitespace_nowrap()
        .child(text.into())
        .into_any_element()
}
