//! One item of the content, for both views (engine.ts:397-421, css:253-503): a list row
//! (`[icon 24] [name] [size 104] [date 120]`, 40 px tall, 8 px radius) or a grid tile (48 px icon
//! box, centred name on two lines, size; 12 px radius). The live item and the copy that slides out
//! on navigation share [`item_content`] and [`item_surface`].

use std::collections::HashSet;
use std::path::Path;
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, App, BoxShadow, Div, ElementId, Entity, FontWeight, MouseButton, Rgba,
    SharedString, Transformation, Window, canvas, div, point, prelude::*, px, radians, relative,
    size,
};
use mk_icons::{FileIcon, Icon, icon};
use mk_theme::{Radius, Spacing, Theme};

use super::super::anim::{
    DROP_HOVER_ICON_SCALE, GRID_ICON_PX, GRID_ICON_SLOT, LIST_ICON_PX, LIST_ICON_SLOT,
    RENAME_REVEAL_DURATION, drop_icon_scale_at, item_press_at, open_press_at,
};
use super::super::drag::{DropTarget, DropWhere, arm_drag};
use super::super::model::{FileEntry, FileFamily, FileViewMode, file_extension, file_family};
use super::super::selection::{click_selection, emit_selection};
use super::super::state::{ExplorerUiState, FrameView, ItemPulse};
use super::super::{EntryFn, PathFn, SelectionFn};
use crate::layout_probe::{self, BoxKind};
use crate::motion::{
    self, Enter, ReflowState, SHAKE_AMPLITUDE, Stagger, reflow_item, ring_pulse, shake,
};

/// Group name of an item, so its background surface can follow the hover of the whole item.
const ITEM_GROUP: &str = "fe-item";
/// List row height (`min-height: 2.5rem`, css:259).
pub(crate) const ROW_HEIGHT: f32 = Spacing::S10;
/// List row horizontal padding (`padding: 0 0.625rem`, css:260).
pub(crate) const ROW_PAD_X: f32 = 10.0;
/// Gap between the list columns (`column-gap: 0.75rem`, css:257).
pub(crate) const COLUMN_GAP: f32 = Spacing::S3;
/// Size column (`6.5rem`, css:10).
pub(crate) const SIZE_COLUMN: f32 = 104.0;
/// Date column (`7.5rem`, css:10).
pub(crate) const DATE_COLUMN: f32 = 120.0;
/// Grid tile width (`minmax(6.75rem, 1fr)`, css:446; gpui wraps fixed tiles).
pub(crate) const TILE_WIDTH: f32 = 108.0;
/// Opacity of cut and dragged items (css:288).
const DIMMED_OPACITY: f32 = 0.45;
/// Hover tint of an unselected item (`color-mix(text 5%)`, css:274).
const HOVER_ALPHA: f32 = 0.05;
/// Sizes and dates of a selected item (`opacity: 0.75`, css:409).
const SELECTED_META_OPACITY: f32 = 0.75;

/// Extra transform of an icon (press squash, view-switch flight, drop pop, ghost tilt).
#[derive(Clone, Copy)]
pub(crate) struct GlyphTransform {
    pub(crate) sx: f32,
    pub(crate) sy: f32,
    pub(crate) scale: f32,
    pub(crate) rotate_rad: f32,
    pub(crate) ext_alpha: f32,
}

impl Default for GlyphTransform {
    fn default() -> Self {
        Self {
            sx: 1.0,
            sy: 1.0,
            scale: 1.0,
            rotate_rad: 0.0,
            ext_alpha: 1.0,
        }
    }
}

/// Icon tint by family (`[data-mk-fx-icon][data-family=...]`, css:337-371); folders take the accent.
pub(crate) fn family_color(family: FileFamily, t: &Theme) -> Rgba {
    match family {
        FileFamily::Folder => t.colors.accent,
        FileFamily::Image => mk_theme::rgb(0xB4489F),
        FileFamily::Pdf => mk_theme::rgb(0xD2453A),
        FileFamily::Doc => mk_theme::rgb(0x3A6FD2),
        FileFamily::Sheet => mk_theme::rgb(0x1F9D5B),
        FileFamily::Slides => mk_theme::rgb(0xE07B16),
        FileFamily::Code => mk_theme::rgb(0x6B5BD2),
        FileFamily::Archive => mk_theme::rgb(0x8A6A3D),
        FileFamily::Media => mk_theme::rgb(0x0F8EA8),
        FileFamily::Other => t.colors.muted,
    }
}

fn transparent_black() -> Rgba {
    Rgba {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.0,
    }
}

/// The icon of `entry` (`glyph_px`) centred in a `slot_px` box. In the grid box the extension sits
/// on a tag over the icon's foot (css:466-480).
pub(crate) fn entry_glyph(
    entry: &FileEntry,
    glyph_px: f32,
    slot_px: f32,
    t: &Theme,
    xf: GlyphTransform,
) -> AnyElement {
    let tint = family_color(file_family(entry), t);
    let scale = xf.scale;
    let svg = if entry.is_dir {
        icon(Icon::Folder, glyph_px, tint)
    } else {
        mk_icons::file_icon(
            FileIcon::for_path(Path::new(entry.name.as_ref())),
            glyph_px,
            tint,
        )
    };
    let has_scale = (scale - 1.0).abs() > 1e-4;
    let has_rot = xf.rotate_rad.abs() > 1e-4;
    let svg = match (has_rot, has_scale) {
        (true, true) => svg.with_transformation(
            Transformation::rotate(radians(xf.rotate_rad)).with_scaling(size(scale, scale)),
        ),
        (true, false) => svg.with_transformation(Transformation::rotate(radians(xf.rotate_rad))),
        (false, true) => svg.with_transformation(Transformation::scale(size(scale, scale))),
        (false, false) => svg,
    };
    // The squash is a size change of the glyph's box (gpui has no transform on elements).
    let dx = glyph_px * (1.0 - xf.sx) / 2.0;
    let dy = glyph_px * (1.0 - xf.sy) / 2.0;
    let glyph = div().relative().flex_none().size(px(glyph_px)).child(
        div()
            .absolute()
            .left(px(dx))
            .right(px(dx))
            .top(px(dy))
            .bottom(px(dy))
            .flex()
            .items_center()
            .justify_center()
            .child(svg),
    );
    let ext = file_extension(entry.name.as_ref());
    let tag = (!entry.is_dir && slot_px >= GRID_ICON_SLOT && !ext.is_empty()).then(|| {
        let tag = ext.chars().take(4).collect::<String>().to_ascii_uppercase();
        div()
            .absolute()
            .left_0()
            .right_0()
            .bottom(relative(0.12))
            .flex()
            .justify_center()
            .child(
                div()
                    .px(px(5.0))
                    .rounded(px(4.0))
                    .bg(tint)
                    .text_color(gpui::white())
                    .text_size(px(9.0))
                    .line_height(relative(1.4))
                    .font_weight(FontWeight::BOLD)
                    .opacity(xf.ext_alpha)
                    .whitespace_nowrap()
                    .child(tag),
            )
    });
    div()
        .relative()
        .flex_none()
        .size(px(slot_px))
        .flex()
        .items_center()
        .justify_center()
        .child(glyph)
        .children(tag)
        .into_any_element()
}

/// Folder: item count (`Vacía`, `1 elemento`, `N elementos`); file: its size or `—`.
pub(crate) fn entry_size_label(entry: &FileEntry) -> SharedString {
    if entry.is_dir {
        SharedString::from(match entry.children.len() {
            0 => "Vacía".to_string(),
            1 => "1 elemento".to_string(),
            n => format!("{n} elementos"),
        })
    } else {
        entry
            .size
            .clone()
            .unwrap_or_else(|| SharedString::new_static("—"))
    }
}

/// How one item looks this frame (shared by the live item and the leaving copy).
pub(crate) struct ItemLook<'a> {
    pub(crate) entry: &'a FileEntry,
    pub(crate) mode: FileViewMode,
    pub(crate) fg: Rgba,
    pub(crate) muted: Rgba,
    pub(crate) selected: bool,
    pub(crate) label_alpha: f32,
    pub(crate) glyph: AnyElement,
    /// Replaces the name (the rename field, or the name blurring in after a rename).
    pub(crate) name: Option<AnyElement>,
}

/// The default name text of an item.
pub(crate) fn name_text(entry: &FileEntry, mode: FileViewMode, label_alpha: f32) -> Div {
    let base = div()
        .min_w_0()
        .overflow_hidden()
        .font_weight(FontWeight::MEDIUM)
        .opacity(label_alpha)
        .child(entry.name.clone());
    match mode {
        FileViewMode::List => base.whitespace_nowrap().text_ellipsis(),
        // Two lines at most, centred (`-webkit-line-clamp: 2`, css:482-491).
        FileViewMode::Grid => base
            .w_full()
            .text_center()
            .text_size(px(13.0))
            .line_height(relative(1.25))
            .line_clamp(2),
    }
}

/// The content of an item (no background): the row's columns or the tile's stack.
pub(crate) fn item_content(look: ItemLook<'_>) -> Div {
    let ItemLook {
        entry,
        mode,
        fg,
        muted,
        selected,
        label_alpha,
        glyph,
        name,
    } = look;
    let meta_color = if selected { fg } else { muted };
    let meta_alpha = label_alpha * if selected { SELECTED_META_OPACITY } else { 1.0 };
    let name = name.unwrap_or_else(|| name_text(entry, mode, label_alpha).into_any_element());
    match mode {
        FileViewMode::List => {
            let date = entry
                .modified
                .clone()
                .unwrap_or_else(|| SharedString::new_static("—"));
            let meta = |w: f32, text: SharedString| {
                div()
                    .w(px(w))
                    .flex_none()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .text_size(px(13.0))
                    .text_color(meta_color)
                    .opacity(meta_alpha)
                    .whitespace_nowrap()
                    .child(text)
            };
            div()
                .relative()
                .size_full()
                .px(px(ROW_PAD_X))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(COLUMN_GAP))
                .text_color(fg)
                .child(glyph)
                .child(div().flex_1().min_w_0().child(name))
                .child(meta(SIZE_COLUMN, entry_size_label(entry)))
                .child(meta(DATE_COLUMN, date))
        }
        FileViewMode::Grid => div()
            .relative()
            .w_full()
            .pt(px(12.0))
            .px(px(6.0))
            .pb(px(10.0))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(5.0))
            .text_color(fg)
            .child(glyph)
            .child(name)
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(meta_color)
                    .opacity(meta_alpha)
                    .whitespace_nowrap()
                    .child(entry_size_label(entry)),
            ),
    }
}

/// Corner radius of an item: rows 8 px (css:261), tiles 12 px (css:457).
pub(crate) fn item_radius(mode: FileViewMode) -> f32 {
    match mode {
        FileViewMode::List => Radius::CONTROL,
        FileViewMode::Grid => Radius::SM,
    }
}

/// The item's background, scaled around its centre by `scale` (the web scales the whole item; gpui
/// cannot scale a div, so the surface is inset instead).
pub(crate) fn item_surface(bg: Rgba, hover: Option<Rgba>, radius: f32, scale: f32) -> Div {
    let inset = relative((1.0 - scale) / 2.0);
    div()
        .absolute()
        .left(inset)
        .right(inset)
        .top(inset)
        .bottom(inset)
        .rounded(px(radius))
        .bg(bg)
        .when_some(hover, |d, h| d.group_hover(ITEM_GROUP, move |s| s.bg(h)))
}

/// Glyph size and slot of a view.
pub(crate) fn glyph_metrics(mode: FileViewMode) -> (f32, f32) {
    match mode {
        FileViewMode::List => (LIST_ICON_PX, LIST_ICON_SLOT),
        FileViewMode::Grid => (GRID_ICON_PX, GRID_ICON_SLOT),
    }
}

/// The callbacks an item fires.
pub(crate) struct ItemCallbacks {
    pub(crate) on_select: Option<PathFn>,
    pub(crate) on_selection_change: Option<SelectionFn>,
    pub(crate) on_open: Option<EntryFn>,
    pub(crate) on_navigate: Option<PathFn>,
}

/// What every item of one render shares.
pub(crate) struct ItemCtx<'a> {
    pub(crate) t: &'a Theme,
    pub(crate) mode: FileViewMode,
    pub(crate) now: Instant,
    pub(crate) frame: &'a FrameView,
    pub(crate) ui_state: &'a Entity<ExplorerUiState>,
    pub(crate) selection_set: &'a HashSet<SharedString>,
    pub(crate) visible_paths: Rc<Vec<SharedString>>,
    pub(crate) selection: Rc<Vec<SharedString>>,
    pub(crate) callbacks: Rc<ItemCallbacks>,
    pub(crate) read_only: bool,
    pub(crate) label_fade: f32,
    pub(crate) icon_flip_scale: f32,
    pub(crate) item_reflow: Option<&'a Rc<std::cell::RefCell<ReflowState>>>,
    pub(crate) icon_reflow: Option<&'a Rc<std::cell::RefCell<ReflowState>>>,
}

/// A live item: selection, cut, drag and drop states, click / double-click, press, rename.
pub(crate) fn render_item(ctx: &ItemCtx<'_>, ix: usize, entry: &FileEntry) -> AnyElement {
    let t = ctx.t;
    let c = t.colors;
    let f = ctx.frame;
    let mode = ctx.mode;
    let path = entry.path.clone();
    let is_sel = ctx.selection_set.contains(&path);
    let dimmed = f.cut.contains(&path) || f.dragging.contains(&path);
    let is_drop_target = f
        .drop_hover
        .as_ref()
        .is_some_and(|dt| dt.where_at == DropWhere::Pane && dt.path == path);
    let drop_pulse = f
        .drop_pulse
        .as_ref()
        .filter(|p| p.where_at == DropWhere::Pane && p.path == path)
        .map(|p| p.started_at);
    let renaming = f.rename_path.as_ref() == Some(&path);
    let shrink = f
        .deleting
        .as_ref()
        .and_then(|(set, sc, op)| set.contains(&path).then_some((*sc, *op)));
    let press_scale = item_press_at(ItemPulse::on(&f.press, &path), ctx.now);
    let (sx, sy) = open_press_at(ItemPulse::on(&f.open_press, &path), ctx.now);
    let surface_scale = press_scale * shrink.map_or(1.0, |(s, _)| s);

    let highlighted = is_sel || is_drop_target;
    let bg = if highlighted {
        t.selected_fill()
    } else {
        transparent_black()
    };
    let fg = if highlighted { t.on_selected() } else { c.text };
    let hover = (!highlighted).then_some(Rgba {
        a: HOVER_ALPHA,
        ..c.text
    });
    let radius = item_radius(mode);

    let label_alpha = ctx.label_fade;
    let lid = if is_drop_target {
        DROP_HOVER_ICON_SCALE
    } else {
        1.0
    };
    let (glyph_px, slot_px) = glyph_metrics(mode);
    let glyph = entry_glyph(
        entry,
        glyph_px,
        slot_px,
        t,
        GlyphTransform {
            sx,
            sy,
            scale: ctx.icon_flip_scale
                * lid
                * drop_icon_scale_at(drop_pulse, ctx.now)
                * shrink.map_or(1.0, |(s, _)| s),
            rotate_rad: 0.0,
            ext_alpha: label_alpha,
        },
    );
    let glyph = match ctx.icon_reflow {
        Some(rf) => reflow_item(
            rf,
            SharedString::from(format!("icon:{path}")),
            ix,
            div().flex_none().child(glyph),
        )
        .into_any_element(),
        None => glyph,
    };

    let name = if renaming {
        f.rename_field.as_ref().map(|field| {
            let invalid = f.note.is_some();
            shake(
                rename_box(field.clone(), invalid, t),
                f.rename_shake_at,
                SHAKE_AMPLITUDE,
            )
            .w_full()
            .into_any_element()
        })
    } else {
        // A renamed item's name blurs in (the `soft` entrance; gpui fades it without the blur).
        ItemPulse::on(&f.renamed, &path).map(|started| {
            motion::enter_with(
                name_text(entry, mode, label_alpha),
                Enter::Soft,
                None,
                0,
                Stagger::new(
                    RENAME_REVEAL_DURATION,
                    std::time::Duration::ZERO,
                    std::time::Duration::ZERO,
                ),
                Some(started),
            )
            .min_w_0()
            .into_any_element()
        })
    };

    let content = item_content(ItemLook {
        entry,
        mode,
        fg,
        muted: c.muted,
        selected: is_sel,
        label_alpha,
        glyph,
        name,
    });

    let (id_prefix, probe_prefix) = match mode {
        FileViewMode::List => ("fe-row", "fe-row"),
        FileViewMode::Grid => ("fe-card", "fe-card"),
    };
    let probe_name = format!("{probe_prefix}-{ix}");
    let selector = probe_name.clone();
    let mut item = div()
        .id(ElementId::Name(SharedString::from(format!(
            "{id_prefix}-{ix}-{path}"
        ))))
        .debug_selector(move || selector)
        .group(ITEM_GROUP)
        .relative()
        .flex_none()
        .when(mode == FileViewMode::List, |d| d.w_full().h(px(ROW_HEIGHT)))
        .when(mode == FileViewMode::Grid, |d| d.w(px(TILE_WIDTH)))
        .when(dimmed, |d| d.opacity(DIMMED_OPACITY))
        .cursor_pointer()
        .child(item_surface(bg, hover, radius, surface_scale))
        .when(is_drop_target, |d| {
            // `[data-mk-fx-drop] { box-shadow: inset 0 0 0 2px var(--mk-accent) }` (css:291).
            d.child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(radius))
                    .border_2()
                    .border_color(c.accent),
            )
        })
        .when_some(drop_pulse, |d, started| {
            d.child(ring_pulse(Some(started), t.selected_fill()).rounded(px(radius)))
        })
        .child(content)
        .child(measure_canvas(ctx.ui_state, path.clone(), entry.is_dir));

    if !renaming {
        item = wire_pointer(item, ctx, entry);
    }
    let marked = layout_probe::mark(item, BoxKind::Widget, probe_name, false);
    let body = match shrink {
        Some((_, alpha)) => div().opacity(alpha).child(marked).into_any_element(),
        None => marked.into_any_element(),
    };
    match ctx.item_reflow {
        Some(rf) => reflow_item(rf, path, ix, body).into_any_element(),
        None => body,
    }
}

/// The inline rename field (`[data-mk-fx-rename]`, css:412-431): 30 px, accent border and a 3 px
/// accent halo; red when the name is wrong.
fn rename_box(field: Entity<crate::text_field::TextField>, invalid: bool, t: &Theme) -> Div {
    let c = t.colors;
    let edge = if invalid { c.error } else { c.accent };
    let mut boxed = div()
        .w_full()
        .h(px(30.0))
        .px(px(8.0))
        .rounded(px(Radius::CONTROL))
        .bg(c.surface_1)
        .border_color(edge)
        .shadow(vec![BoxShadow {
            color: Rgba { a: 0.22, ..edge }.into(),
            offset: point(px(0.0), px(0.0)),
            blur_radius: px(0.0),
            spread_radius: px(3.0),
        }])
        .flex()
        .items_center()
        .child(field);
    let width = px(1.5).into();
    let style = boxed.style();
    style.border_widths.top = Some(width);
    style.border_widths.right = Some(width);
    style.border_widths.bottom = Some(width);
    style.border_widths.left = Some(width);
    boxed
}

/// Records the item's bounds (drag origin, keyboard columns) and folders as drop targets.
fn measure_canvas(
    ui_state: &Entity<ExplorerUiState>,
    path: SharedString,
    is_dir: bool,
) -> impl IntoElement {
    let st = ui_state.clone();
    canvas(
        move |bounds, _, cx| {
            let geometry = st.read(cx).geometry.clone();
            geometry
                .item_bounds
                .borrow_mut()
                .insert(path.clone(), bounds);
            if is_dir {
                geometry.drop_targets.borrow_mut().push(DropTarget {
                    path,
                    where_at: DropWhere::Pane,
                    bounds,
                });
            }
        },
        |_, (), _, _| {},
    )
    .absolute()
    .inset_0()
}

fn wire_pointer(
    item: gpui::Stateful<Div>,
    ctx: &ItemCtx<'_>,
    entry: &FileEntry,
) -> gpui::Stateful<Div> {
    let allow_drag = !ctx.read_only;
    let st_down = ctx.ui_state.clone();
    let path_down = entry.path.clone();
    let entry_down = entry.clone();
    let st_click = ctx.ui_state.clone();
    let entry_click = entry.clone();
    let visible = ctx.visible_paths.clone();
    let selection = ctx.selection.clone();
    let callbacks = ctx.callbacks.clone();
    let was_selected = ctx.selection_set.contains(&entry.path);
    item.on_mouse_down(MouseButton::Left, move |ev, window, cx| {
        if allow_drag {
            st_down.update(cx, |st, _| arm_drag(st, &path_down, &entry_down, ev));
            window.refresh();
        }
    })
    .on_click(move |ev, window, cx| {
        on_item_click(
            &st_click,
            &entry_click,
            &visible,
            &selection,
            was_selected,
            &callbacks,
            ev,
            window,
            cx,
        );
    })
}

#[expect(
    clippy::too_many_arguments,
    reason = "a click handler's captured context, unpacked once"
)]
fn on_item_click(
    st: &Entity<ExplorerUiState>,
    entry: &FileEntry,
    visible: &[SharedString],
    selection: &[SharedString],
    was_selected: bool,
    callbacks: &ItemCallbacks,
    ev: &gpui::ClickEvent,
    window: &mut Window,
    cx: &mut App,
) {
    let suppressed = st.update(cx, |st, _| std::mem::take(&mut st.suppress_next_click));
    if suppressed {
        return;
    }
    let mods = ev.modifiers();
    let ctrl = mods.control || mods.platform;
    let path = &entry.path;
    let plain = !ctrl && !mods.shift;
    let change = st.update(cx, |st, cx| {
        let change = click_selection(
            st.anchor.as_ref(),
            path,
            visible,
            selection,
            ctrl,
            mods.shift,
        );
        if let Some(anchor) = &change.anchor {
            st.anchor = Some(anchor.clone());
        }
        // Only a fresh single click scales the item (engine.ts:835-838).
        if plain && !was_selected && ev.click_count() < 2 {
            st.press = ItemPulse::now(path.clone());
            cx.notify();
        }
        change
    });
    emit_selection(
        change.selection,
        &callbacks.on_selection_change,
        &callbacks.on_select,
        window,
        cx,
    );
    if ev.click_count() >= 2 {
        open_entry(st, entry, callbacks, window, cx);
    }
}

/// Opens an entry: a folder navigates, a file presses its icon and calls `on_open` (engine.ts:609-617).
pub(crate) fn open_entry(
    st: &Entity<ExplorerUiState>,
    entry: &FileEntry,
    callbacks: &ItemCallbacks,
    window: &mut Window,
    cx: &mut App,
) {
    if entry.is_dir {
        if let Some(f) = &callbacks.on_navigate {
            f(entry.path.clone(), window, cx);
        }
        return;
    }
    st.update(cx, |st, cx| {
        st.open_press = ItemPulse::now(entry.path.clone());
        cx.notify();
    });
    if let Some(f) = &callbacks.on_open {
        f(entry.clone(), window, cx);
    }
}
