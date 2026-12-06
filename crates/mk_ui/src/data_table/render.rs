//! Rendering of [`DataTable`](super::DataTable).

use std::collections::HashSet;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, ClickEvent, Context, ElementId, Entity, FontWeight, HighlightStyle,
    IntoElement, ParentElement, Render, Rgba, SharedString, Styled, StyledText, Transformation,
    Window, div, prelude::*, px, radians,
};
use mk_icons::{Icon, icon};
use mk_theme::{Theme, motion::ease};

use crate::button::Button;
use crate::empty_state::EmptyState;
use crate::focus;
use crate::menu::{Menu, MenuDensity, MenuItem};
use crate::motion::{self, DrawPath, FlowIn, Stagger, progress, reduced_motion, request_frame};
use crate::pagination::Pagination;
use crate::popover::{Placement, Popover};
use crate::positioner::{Align, Side};
use crate::skeleton::{Skeleton, SkeletonAnimation};

use super::{
    BULK_OFFSET, CHECK_POP_DURATION, CHECK_WIPE_DURATION, ColumnAlign, DataAction, DataColumn,
    DataColumnType, DataRow, DataTable, DataTableLabels, DataValue, PAGE_SLIDE_DURATION,
    PAGE_SLIDE_OFFSET, PAGE_SLIDE_STAGGER, RowId, VIRTUAL_HEIGHT, fill, highlight_ranges,
    text_of_column,
};

// ---------------------------------------------------------------------------------------------
// Checks

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CheckState {
    Unchecked,
    Checked,
    Mixed,
}

#[derive(Clone, Copy, Debug)]
struct CheckAnim {
    initialized: bool,
    previous: CheckState,
    started: Option<Instant>,
}

type CheckClickFn = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// The web check (`engine.ts:656-676`): 18 px box, 5 px radius, accent fill when chosen and a
/// tick that draws itself. Checking pops `0.8 -> 1` in 350 ms `CLICK` and the stroke wipes in
/// 300 ms `WIPE`; unchecking shows the empty box at once, as the web's `paintCheck`.
fn table_check(
    id: SharedString,
    theme: &Theme,
    state: CheckState,
    window: &mut Window,
    cx: &mut App,
    on_click: Option<CheckClickFn>,
) -> AnyElement {
    let c = theme.colors;
    let key = ElementId::Name(SharedString::from(format!("{id}-check")));
    let anim = window
        .use_keyed_state(key, cx, |_, _| CheckAnim {
            initialized: false,
            previous: state,
            started: None,
        })
        .update(cx, |anim, _| {
            if !anim.initialized {
                anim.initialized = true;
                anim.previous = state;
                anim.started = None;
            } else if anim.previous != state {
                anim.previous = state;
                anim.started = if state == CheckState::Unchecked || reduced_motion() {
                    None
                } else {
                    Some(motion::now())
                };
            }
            *anim
        });
    let started = if reduced_motion() { None } else { anim.started };
    let now = motion::now();
    let pop = started
        .map(|at| progress(at, CHECK_POP_DURATION, now))
        .unwrap_or(1.0);
    if pop < 1.0 {
        request_frame(window);
    }
    let scale = 0.8 + 0.2 * ease::CLICK.solve(pop);
    let active = state != CheckState::Unchecked;
    let box_size = 18.0 * scale;
    let mut mark = div()
        .size(px(box_size))
        .flex_none()
        .rounded(px(5.0))
        .border_2()
        .border_color(if active { c.accent } else { c.outline })
        .bg(if active {
            c.accent
        } else {
            Rgba { a: 0.0, ..c.accent }
        })
        .flex()
        .items_center()
        .justify_center();
    match state {
        CheckState::Checked => {
            mark = mark.child(div().size(px(box_size * 0.86)).child(
                DrawPath::check(c.on_accent).width(px(2.0)).animate(
                    started,
                    CHECK_WIPE_DURATION,
                    ease::WIPE,
                ),
            ));
        }
        CheckState::Mixed => {
            let p = started
                .map(|at| progress(at, CHECK_WIPE_DURATION, now))
                .unwrap_or(1.0);
            if p < 1.0 {
                request_frame(window);
            }
            let w = 10.0 * ease::WIPE.solve(p).clamp(0.0, 1.0);
            mark = mark.child(
                div()
                    .w(px(w.max(0.5)))
                    .h(px(2.0))
                    .rounded(px(1.0))
                    .bg(c.on_accent),
            );
        }
        CheckState::Unchecked => {}
    }
    let slot = div()
        .id(ElementId::Name(SharedString::from(format!("{id}-slot"))))
        .size(px(18.0))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .child(mark);
    if let Some(handler) = on_click {
        slot.cursor_pointer()
            .on_click(move |event, window, cx| {
                handler(event, window, cx);
            })
            .into_any_element()
    } else {
        slot.into_any_element()
    }
}

// ---------------------------------------------------------------------------------------------
// Rows

struct ColumnView {
    key: SharedString,
    align: ColumnAlign,
    kind: DataColumnType,
    width: Option<f32>,
    text: SharedString,
    value: DataValue,
    render: Option<super::RenderCellFn>,
}

impl Clone for ColumnView {
    fn clone(&self) -> Self {
        Self {
            key: self.key.clone(),
            align: self.align,
            kind: self.kind,
            width: self.width,
            text: self.text.clone(),
            value: self.value.clone(),
            render: self.render.clone(),
        }
    }
}

struct RowCtx {
    table_id: SharedString,
    id: RowId,
    row: DataRow,
    columns: Vec<ColumnView>,
    selected: bool,
    active: bool,
    menu_open: bool,
    focused: bool,
    theme: Theme,
    query: SharedString,
    actions: Rc<Vec<DataAction>>,
    selectable: bool,
    striped: bool,
    dividers: bool,
    row_height: f32,
    pad_x: f32,
    rank: usize,
    dx: f32,
    opacity: f32,
}

struct RowFactory {
    table_id: SharedString,
    columns: Rc<Vec<DataColumn>>,
    hidden: Rc<HashSet<SharedString>>,
    rows: Rc<Vec<DataRow>>,
    selection: Rc<HashSet<RowId>>,
    active: Option<RowId>,
    menu_row: Option<RowId>,
    theme: Theme,
    labels: DataTableLabels,
    query: SharedString,
    actions: Rc<Vec<DataAction>>,
    selectable: bool,
    focused: bool,
    striped: bool,
    dividers: bool,
    row_height: f32,
    pad_x: f32,
    page_started: Option<Instant>,
    page_dir: i32,
    shown_len: usize,
    at: Instant,
}

impl RowFactory {
    fn ctx(&self, row_ix: usize, rank: usize) -> RowCtx {
        let row = self.rows[row_ix].clone();
        let columns: Vec<ColumnView> = self
            .columns
            .iter()
            .filter(|column| !self.hidden.contains(&column.key))
            .map(|column| ColumnView {
                key: column.key.clone(),
                align: column.align,
                kind: column.kind,
                width: column.width,
                text: text_of_column(&row, column, &self.labels),
                value: row.value(column.key.as_ref()).clone(),
                render: column.render.clone(),
            })
            .collect();
        let (dx, opacity) = page_pose(
            self.page_started,
            self.page_dir,
            rank,
            self.shown_len,
            self.at,
        );
        RowCtx {
            table_id: self.table_id.clone(),
            id: row.id().clone(),
            row,
            columns,
            selected: self.selection.contains(self.rows[row_ix].id()),
            active: self.active.as_ref() == Some(self.rows[row_ix].id()),
            menu_open: self.menu_row.as_ref() == Some(self.rows[row_ix].id()),
            focused: self.focused,
            theme: self.theme,
            query: self.query.clone(),
            actions: self.actions.clone(),
            selectable: self.selectable,
            striped: self.striped,
            dividers: self.dividers,
            row_height: self.row_height,
            pad_x: self.pad_x,
            rank,
            dx,
            opacity,
        }
    }
}

fn page_pose(
    started: Option<Instant>,
    direction: i32,
    rank: usize,
    count: usize,
    at: Instant,
) -> (f32, f32) {
    if reduced_motion() {
        return (0.0, 1.0);
    }
    let Some(start) = started else {
        return (0.0, 1.0);
    };
    let stagger = Stagger::new(PAGE_SLIDE_DURATION, PAGE_SLIDE_STAGGER, Duration::ZERO);
    let elapsed = at.saturating_duration_since(start);
    if elapsed >= stagger.total(count) {
        return (0.0, 1.0);
    }
    let p = stagger.progress(elapsed, rank);
    let eased = crate::motion::gsap::POWER2_OUT.solve(p).clamp(0.0, 1.0);
    (direction as f32 * PAGE_SLIDE_OFFSET * (1.0 - eased), eased)
}

fn cell_text(ctx: &RowCtx, column: &ColumnView) -> AnyElement {
    let c = ctx.theme.colors;
    let ty = ctx.theme.typography;
    let text = column.text.clone();
    let ranges = if ctx.query.trim().is_empty() {
        Vec::new()
    } else {
        highlight_ranges(text.as_ref(), &ctx.query)
    };
    let style = HighlightStyle {
        background_color: Some(
            Rgba {
                a: 0.28,
                ..c.accent
            }
            .into(),
        ),
        ..Default::default()
    };
    let body = if ranges.is_empty() {
        div()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .child(text)
            .into_any_element()
    } else {
        div()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .child(StyledText::new(text).with_highlights(ranges.into_iter().map(|r| (r, style))))
            .into_any_element()
    };
    div()
        .flex()
        .items_center()
        .font_family(ty.ui_family)
        .text_size(px(ty.ui_size_body))
        .text_color(c.text)
        .child(body)
        .into_any_element()
}

fn cell_content(ctx: &RowCtx, column: &ColumnView) -> AnyElement {
    let c = ctx.theme.colors;
    if let Some(render) = &column.render {
        return render(&column.value, &ctx.row, &ctx.theme);
    }
    if column.kind == DataColumnType::Boolean {
        let on = matches!(column.value, DataValue::Bool(true));
        return div()
            .flex_none()
            .px(px(8.0))
            .py(px(2.0))
            .rounded(px(8.0))
            .bg(if on {
                ctx.theme.selected_fill()
            } else {
                c.surface_3
            })
            .text_color(if on { ctx.theme.on_selected() } else { c.text })
            .text_size(px(12.0))
            .font_weight(FontWeight::SEMIBOLD)
            .whitespace_nowrap()
            .child(column.text.clone())
            .into_any_element();
    }
    cell_text(ctx, column)
}

fn row_menu(
    ctx: &RowCtx,
    this: Entity<DataTable>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let id = ctx.id.clone();
    let this_button = this.clone();
    let button_id = ElementId::Name(SharedString::from(format!(
        "{}-row-menu-button-{}",
        ctx.table_id, ctx.id
    )));
    let ring = ctx.theme.focus_ring();
    let focus_handle = focus::handle(window, cx, &button_id);
    let mut button = div()
        .id(button_id.clone())
        .occlude()
        .size(px(32.0))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(8.0))
        .bg(if ctx.menu_open {
            ctx.theme.colors.surface_3
        } else {
            Rgba {
                a: 0.0,
                ..ctx.theme.colors.text
            }
        })
        .text_color(if ctx.menu_open {
            ctx.theme.colors.text
        } else {
            ctx.theme.colors.muted
        })
        .cursor_pointer()
        .hover({
            let hover = ctx.theme.colors.surface_3;
            move |style| style.bg(hover)
        })
        .child(icon(Icon::Dots, 18.0, ctx.theme.colors.muted))
        .on_click(move |_, window, cx| {
            let focus = this_button.read(cx).focus.clone();
            window.focus(&focus);
            this_button.update(cx, |table, cx| table.open_row_menu(&id, cx));
            cx.stop_propagation();
        });
    button = focus::wire(button, Some(focus_handle), &button_id, 8.0, ring);

    let action_items: Vec<MenuItem> = ctx
        .actions
        .iter()
        .map(|action: &DataAction| {
            let this_select = this.clone();
            let row = ctx.id.clone();
            let action_id = action.id.clone();
            MenuItem::action(action.id.clone(), action.label.clone())
                .danger(action.danger)
                .on_select(move |_, cx| {
                    this_select.update(cx, |table, cx| {
                        table.run_action(&row, &action_id, cx);
                    });
                })
        })
        .collect();
    let this_dismiss = this;
    let row_dismiss = ctx.id.clone();
    let menu = Menu::new(
        SharedString::from(format!("{}-row-menu-{}", ctx.table_id, ctx.id)),
        &ctx.theme,
    )
    .trigger(button)
    .open(ctx.menu_open)
    .density(MenuDensity::Compact)
    .side(Side::Bottom)
    .align(Align::End)
    .min_width(160.0)
    .max_width(280.0)
    .items(action_items)
    .on_dismiss(move |_, cx| {
        this_dismiss.update(cx, |table, cx| {
            if table.menu_row.as_ref() == Some(&row_dismiss) {
                table.menu_row = None;
                cx.notify();
            }
        });
    });
    menu.into_any_element()
}

fn build_row(
    ctx: RowCtx,
    this: Entity<DataTable>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let c = ctx.theme.colors;
    let tree = ctx.theme.typography;
    let hover = Rgba { a: 0.03, ..c.text };
    let hover_selected = Rgba {
        a: 0.11,
        ..c.accent
    };
    let selected_bg = Rgba {
        a: 0.07,
        ..c.accent
    };
    let stripe = Rgba { a: 0.03, ..c.text };
    let base = if ctx.selected {
        selected_bg
    } else if ctx.striped && ctx.rank % 2 == 1 {
        stripe
    } else {
        Rgba { a: 0.0, ..c.text }
    };
    let divider = c.outline_soft;
    let row_id = ElementId::Name(SharedString::from(format!(
        "{}-row-{}",
        ctx.table_id, ctx.id
    )));
    let debug = format!("dt-row-{}", ctx.id);
    let this_click = this.clone();
    let click_id = ctx.id.clone();
    let this_check = this.clone();
    let check_id = ctx.id.clone();
    let table_id = ctx.table_id.clone();
    let selected = ctx.selected;
    let active = ctx.active;
    let focused = ctx.focused;
    let row_height = ctx.row_height;
    let pad_x = ctx.pad_x;
    let dividers = ctx.dividers;
    let selectable = ctx.selectable;
    let rank = ctx.rank;
    let dx = ctx.dx;
    let opacity = ctx.opacity;
    let theme = ctx.theme;

    let mut row = div()
        .id(row_id)
        .debug_selector(move || debug)
        .relative()
        .w_full()
        .h(px(row_height))
        .flex_none()
        .pl(px(3.0))
        .flex()
        .flex_row()
        .items_center()
        .bg(base)
        .when(ctx.striped && rank % 2 == 1 && !ctx.selected, |d| {
            d.bg(stripe)
        })
        .when(dividers, |d| d.border_b(px(1.0)).border_color(divider))
        .when(dx.abs() > 0.01, |d| d.left(px(dx)))
        .when(opacity < 1.0, |d| d.opacity(opacity))
        .hover(move |style| style.bg(if selected { hover_selected } else { hover }))
        .on_click(move |_, window, cx| {
            let focus = this_click.read(cx).focus.clone();
            window.focus(&focus);
            this_click.update(cx, |table, cx| {
                table.activate_row(&click_id, cx);
            });
        });

    if ctx.selected {
        row = row.child(
            div()
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .bottom(px(0.0))
                .w(px(3.0))
                .bg(c.accent),
        );
    }

    if selectable {
        let this = this_check;
        let id = check_id;
        let check = table_check(
            SharedString::from(format!("{table_id}-check-{}", id)),
            &theme,
            if selected {
                CheckState::Checked
            } else {
                CheckState::Unchecked
            },
            window,
            cx,
            Some(Rc::new(move |event, window, cx| {
                let focus = this.read(cx).focus.clone();
                window.focus(&focus);
                let shift = event.modifiers().shift;
                this.update(cx, |table, cx| table.toggle_row(&id, shift, cx));
                cx.stop_propagation();
            })),
        );
        row = row.child(
            div()
                .w(px(34.0))
                .flex_none()
                .flex()
                .items_center()
                .justify_start()
                .child(check),
        );
    }

    for column in &ctx.columns {
        let mut cell = div()
            .h_full()
            .flex()
            .items_center()
            .min_w_0()
            .px(px(pad_x))
            .font_family(tree.ui_family)
            .text_size(px(tree.ui_size_body));
        cell = match column.align {
            ColumnAlign::Start => cell.justify_start(),
            ColumnAlign::Center => cell.justify_center(),
            ColumnAlign::End => cell.justify_end(),
        };
        cell = match column.width {
            Some(width) => cell.w(px(width)).flex_shrink_0(),
            None => cell.flex_1().min_w_0(),
        };
        row = row.child(cell.child(cell_content(&ctx, column)));
    }

    if !ctx.actions.is_empty() {
        row = row.child(
            div()
                .w(px(44.0))
                .flex_none()
                .flex()
                .items_center()
                .justify_end()
                .pr(px(6.0))
                .child(row_menu(&ctx, this, window, cx)),
        );
    }

    if active && focused {
        row = row.child(
            div()
                .absolute()
                .inset_0()
                .rounded(px(6.0))
                .border_2()
                .border_color(theme.focus_ring()),
        );
    }

    row.into_any_element()
}

// ---------------------------------------------------------------------------------------------
// Header

impl DataTable {
    fn header(
        &self,
        shown: &[usize],
        sort_angle: f32,
        this: Entity<DataTable>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let c = self.theme.colors;
        let ty = self.theme.typography;
        let (head_h, pad_x) = (self.density.head_height(), self.density.pad_x());
        let divider = c.outline_soft;
        let selectable = self.selectable;
        let page_ids: Vec<RowId> = shown.iter().map(|&ix| self.rows[ix].id().clone()).collect();
        let chosen = page_ids
            .iter()
            .filter(|id| self.selection.contains(*id))
            .count();
        let head_state = if chosen == 0 {
            CheckState::Unchecked
        } else if chosen == page_ids.len() && !page_ids.is_empty() {
            CheckState::Checked
        } else {
            CheckState::Mixed
        };
        let this_check = this.clone();
        let mut row = div()
            .relative()
            .w_full()
            .h(px(head_h))
            .flex_none()
            .pl(px(3.0))
            .flex()
            .flex_row()
            .items_center()
            .bg(c.surface_2)
            .border_b(px(1.0))
            .border_color(divider)
            .font_family(ty.ui_family)
            .text_size(px(12.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(c.muted);

        if selectable {
            let check = table_check(
                SharedString::from(format!("{}-head-check", self.id)),
                &self.theme,
                head_state,
                window,
                cx,
                Some(Rc::new(move |_, window, cx| {
                    let focus = this_check.read(cx).focus.clone();
                    window.focus(&focus);
                    this_check.update(cx, |table, cx| table.toggle_page_selection(cx));
                    cx.stop_propagation();
                })),
            );
            row = row.child(
                div()
                    .w(px(34.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_start()
                    .child(check),
            );
        }

        for column in self.visible_columns() {
            let mut cell = div().h_full().flex().items_center().min_w_0().px(px(pad_x));
            cell = match column.align {
                ColumnAlign::Start => cell.justify_start(),
                ColumnAlign::Center => cell.justify_center(),
                ColumnAlign::End => cell.justify_end(),
            };
            cell = match column.width {
                Some(width) => cell.w(px(width)).flex_shrink_0(),
                None => cell.flex_1().min_w_0(),
            };
            let active_sort = self
                .sort
                .as_ref()
                .filter(|sort| sort.key == column.key)
                .map(|sort| sort.direction);
            let key = column.key.clone();
            let this_sort = this.clone();
            let sort_id = ElementId::Name(SharedString::from(format!(
                "{}-sort-{}",
                self.id, column.key
            )));
            let ring = self.theme.focus_ring();
            let handle = focus::handle(window, cx, &sort_id);
            let label = div()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(column.label.clone());
            let arrow = icon(Icon::ArrowUp, 12.0, c.text).with_transformation(
                Transformation::rotate(radians(if active_sort.is_some() {
                    sort_angle.to_radians()
                } else {
                    0.0
                })),
            );
            let arrow = div()
                .flex_none()
                .opacity(if active_sort.is_some() { 1.0 } else { 0.0 })
                .when(active_sort.is_none(), |d| d.hover(|s| s.opacity(0.45)))
                .child(arrow);
            let mut inner = div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .when(column.align == ColumnAlign::End, |d| d.flex_row_reverse())
                .child(label)
                .child(arrow);
            if column.sortable {
                let button = div()
                    .id(sort_id.clone())
                    .occlude()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .mx(px(-6.0))
                    .px(px(6.0))
                    .py(px(4.0))
                    .rounded(px(6.0))
                    .cursor_pointer()
                    .hover(move |s| s.bg(Rgba { a: 0.06, ..c.text }))
                    .on_click(move |_, window, cx| {
                        let focus = this_sort.read(cx).focus.clone();
                        window.focus(&focus);
                        this_sort.update(cx, |table, cx| {
                            table.cycle_sort(key.clone(), cx);
                        });
                        cx.stop_propagation();
                    })
                    .child(inner);
                let button = focus::wire(button, Some(handle), &sort_id, 6.0, ring);
                cell = cell.child(button);
            } else {
                inner = inner.flex_none();
                cell = cell.child(inner);
            }
            row = row.child(cell);
        }

        if self.has_row_actions() {
            row = row.child(
                div()
                    .w(px(44.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_end()
                    .pr(px(6.0))
                    .child(
                        div()
                            .text_size(px(11.0))
                            .opacity(0.0)
                            .child(self.labels.actions.clone()),
                    ),
            );
        }
        row.into_any_element()
    }
}

// ---------------------------------------------------------------------------------------------
// Render

impl Render for DataTable {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::ensure_init(cx);
        self.sync_search_placeholder(cx);
        self.ensure_active(cx);
        if self.filters_open {
            self.ensure_filter_fields(cx);
        }
        let at = motion::now();
        self.reflow.borrow_mut().begin_frame(at);

        let c = self.theme.colors;
        let ty = self.theme.typography;
        let results = self.filtered_sorted();
        let total = results.len();
        let pages = self.page_count_of(total);
        if self.page >= pages {
            self.page = pages.saturating_sub(1);
        }
        let range = self.page_slice(&results);
        let shown: Vec<usize> = results[range].to_vec();
        let shown_len = shown.len();
        let virtualized = self.virtualized(shown_len);
        let focused = self.focus.is_focused(window);
        let this = cx.entity();

        if self.page_started.is_some_and(|start| {
            at.saturating_duration_since(start)
                >= Stagger::new(PAGE_SLIDE_DURATION, PAGE_SLIDE_STAGGER, Duration::ZERO)
                    .total(shown_len)
        }) {
            self.page_started = None;
        }
        if self.page_started.is_some() {
            request_frame(window);
        }
        let sort_angle = self.sort_angle.tick(window);
        let bulk_value = self.bulk.tick(window);
        let bulk_shown = self.bulk_visible() || bulk_value > 0.001;

        // The factory snapshots the table for the row closure (virtualized rows are built later).
        let factory = RowFactory {
            table_id: self.id.clone(),
            columns: self.columns.clone(),
            hidden: Rc::new(self.hidden.clone()),
            rows: self.rows.clone(),
            selection: Rc::new(self.selection.clone()),
            active: self.active.clone(),
            menu_row: self.menu_row.clone(),
            theme: self.theme,
            labels: self.labels.clone(),
            query: SharedString::from(self.query.clone()),
            actions: self.actions.clone(),
            selectable: self.selectable,
            focused,
            striped: self.striped,
            dividers: self.dividers,
            row_height: self.density.row_height(),
            pad_x: self.density.pad_x(),
            page_started: self.page_started,
            page_dir: self.page_dir,
            shown_len,
            at,
        };

        // Toolbar -----------------------------------------------------------------------------
        let mut bar = div()
            .w_full()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.0));
        if self.show_search {
            let search = div()
                .flex()
                .flex_1()
                .min_w(px(224.0))
                .items_center()
                .gap(px(8.0))
                .h(px(40.0))
                .px(px(14.0))
                .rounded(px(12.0))
                .bg(c.surface_3)
                .text_color(c.muted)
                .child(icon(Icon::Search, 16.0, c.muted))
                .child(div().flex_1().min_w_0().child(self.search.clone()));
            bar = bar.child(search);
        }
        let mut tools = div().flex().gap(px(6.0));
        if self.show_filters && self.columns.iter().any(|column| column.filterable) {
            let active_filters = self
                .filters
                .iter()
                .filter(|(_, value)| !value.trim().is_empty())
                .count();
            let this_toggle = this.clone();
            let filters_btn = tool_button(
                ElementId::Name(SharedString::from(format!("{}-filters", self.id))),
                &self.theme,
                "Filtros",
                icon(Icon::Tune, 16.0, c.text),
                active_filters,
                window,
                cx,
                move |_, _, cx| {
                    this_toggle.update(cx, |table, cx| {
                        if table.filters_open {
                            table.filters_open = false;
                        } else {
                            table.open_filters(cx);
                        }
                        cx.notify();
                    });
                },
            );
            let this_dismiss = this.clone();
            let popover = Popover::new(
                SharedString::from(format!("{}-filters-pop", self.id)),
                &self.theme,
            )
            .trigger(filters_btn)
            .open(self.filters_open)
            .placement(Placement::BottomStart)
            .width(320.0)
            .padding(16.0)
            .on_dismiss(move |_, cx| {
                this_dismiss.update(cx, |table, cx| {
                    table.filters_open = false;
                    cx.notify();
                });
            })
            .children(self.filter_panel(window, cx));
            tools = tools.child(popover);
        }
        if self.show_columns_menu && self.columns.iter().any(|column| column.hideable) {
            let this_toggle = this.clone();
            let columns_btn = tool_button(
                ElementId::Name(SharedString::from(format!("{}-columns", self.id))),
                &self.theme,
                "Columnas",
                icon(Icon::Layout, 16.0, c.text),
                0,
                window,
                cx,
                move |_, _, cx| {
                    this_toggle.update(cx, |table, cx| {
                        table.columns_open = !table.columns_open;
                        cx.notify();
                    });
                },
            );
            let this_dismiss = this.clone();
            let items: Vec<MenuItem> = self
                .columns
                .iter()
                .filter(|column| column.hideable)
                .map(|column| {
                    let this_select = this.clone();
                    let key = column.key.clone();
                    MenuItem::action(column.key.clone(), column.label.clone())
                        .checked(!self.hidden.contains(&column.key))
                        .on_select(move |_, cx| {
                            this_select.update(cx, |table, cx| {
                                table.toggle_column(&key, cx);
                                table.columns_open = false;
                                cx.notify();
                            });
                        })
                })
                .collect();
            let menu = Menu::new(
                SharedString::from(format!("{}-columns-menu", self.id)),
                &self.theme,
            )
            .trigger(columns_btn)
            .open(self.columns_open)
            .density(MenuDensity::Compact)
            .side(Side::Bottom)
            .align(Align::End)
            .min_width(180.0)
            .max_width(320.0)
            .items(items)
            .on_dismiss(move |_, cx| {
                this_dismiss.update(cx, |table, cx| {
                    table.columns_open = false;
                    cx.notify();
                });
            });
            tools = tools.child(menu);
        }
        bar = bar.child(tools);

        let bar_wrap = div().relative().min_h(px(40.0)).w_full();
        let bar_wrap = if bulk_shown {
            bar_wrap.child(div().opacity(bar_visible(bulk_value)).child(bar))
        } else {
            bar_wrap.child(bar)
        };

        let bulk = if bulk_shown {
            Some(bulk_bar(self, bulk_value, this.clone(), window, cx))
        } else {
            None
        };

        // Table panel -------------------------------------------------------------------------
        let panel_id = ElementId::Name(SharedString::from(format!("{}-panel", self.id)));
        let min_width = px(self.min_width());
        let empty = !self.loading && total == 0;

        let mut panel_body = div().w_full().min_w(min_width).flex().flex_col();

        if self.loading {
            panel_body = panel_body
                .child(self.header(&shown, sort_angle, this.clone(), window, cx))
                .child(self.skeleton_body(window));
        } else if empty {
            let searching = !self.rows.is_empty();
            let title = if searching {
                self.labels.no_results.clone()
            } else {
                self.empty_title
                    .clone()
                    .unwrap_or_else(|| self.labels.no_data.clone())
            };
            let description = if searching {
                self.labels.no_results_hint.clone()
            } else {
                self.empty_description
                    .clone()
                    .unwrap_or_else(|| self.labels.no_data_hint.clone())
            };
            let this_clear = this.clone();
            let mut state = EmptyState::new(&self.theme, title)
                .icon(if searching { Icon::Search } else { Icon::Files })
                .body(description)
                .padding_y(24.0);
            if searching {
                let action = Button::outlined(
                    SharedString::from(format!("{}-clear-all", self.id)),
                    &self.theme,
                    self.labels.clear_all.clone(),
                )
                .size(crate::ButtonSize::Sm)
                .on_click(move |_, _, cx| {
                    this_clear.update(cx, |table, cx| {
                        table.query.clear();
                        let field = table.search.clone();
                        field.update(cx, |field, cx| field.set_text("", cx));
                        table.clear_filters(cx);
                        table.ensure_active(cx);
                        cx.notify();
                    });
                });
                state = state.action(action);
            }
            panel_body = panel_body
                .child(div().w_full().min_w(px(0.0)).child(state))
                .child(div().h(px(8.0)));
        } else {
            panel_body =
                panel_body.child(self.header(&shown, sort_angle, this.clone(), window, cx));
            if virtualized {
                panel_body = panel_body.child(self.virtual_body(
                    shown.clone(),
                    factory,
                    this.clone(),
                    window,
                    cx,
                ));
            } else {
                panel_body = panel_body.child(self.reflow_body(
                    shown.clone(),
                    factory,
                    this.clone(),
                    window,
                    cx,
                ));
            }
        }

        let scroll_id = ElementId::Name(SharedString::from(format!("{}-scroll", self.id)));
        let panel_scroll = div()
            .id(scroll_id)
            .w_full()
            .overflow_x_scroll()
            .child(panel_body);
        let mut panel = div()
            .id(panel_id.clone())
            .relative()
            .w_full()
            .rounded(px(20.0))
            .border_1()
            .border_color(c.outline_soft)
            .bg(c.surface_1)
            .overflow_hidden()
            .child(panel_scroll);
        let key_this = this.clone();
        panel = focus::wire(
            panel,
            Some(self.focus.clone()),
            &panel_id,
            20.0,
            self.theme.focus_ring(),
        )
        .on_key_down(move |event, window, cx| {
            key_this.update(cx, |table, cx| table.handle_key(event, window, cx));
        });

        // Foot --------------------------------------------------------------------------------
        let foot = self.foot(total, pages, this, window, cx);

        let mut root = div()
            .id(ElementId::Name(SharedString::from(format!(
                "{}-root",
                self.id
            ))))
            .w_full()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .font_family(ty.ui_family)
            .text_size(px(14.0))
            .text_color(c.text);
        if let Some(bulk) = bulk {
            root = root.child(
                div()
                    .relative()
                    .min_h(px(40.0))
                    .w_full()
                    .child(bar_wrap)
                    .child(bulk),
            );
        } else {
            root = root.child(bar_wrap);
        }
        root.child(panel).child(foot).into_any_element()
    }
}

fn bar_visible(value: f32) -> f32 {
    if value < 0.0 { 0.0 } else { value.min(1.0) }
}

// ---------------------------------------------------------------------------------------------
// Toolbar pieces

#[allow(clippy::too_many_arguments)]
fn tool_button(
    id: ElementId,
    theme: &Theme,
    text: impl Into<SharedString>,
    glyph: impl IntoElement,
    badge: usize,
    window: &mut Window,
    cx: &mut App,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let c = theme.colors;
    let handle = focus::handle(window, cx, &id);
    let text = text.into();
    let mut content = div().flex().items_center().gap(px(6.0)).child(glyph).child(
        div()
            .font_weight(FontWeight::MEDIUM)
            .whitespace_nowrap()
            .child(text),
    );
    if badge > 0 {
        content = content.child(
            div()
                .flex_none()
                .h(px(20.0))
                .min_w(px(20.0))
                .px(px(4.0))
                .rounded(px(10.0))
                .bg(c.accent)
                .text_color(c.on_accent)
                .text_size(px(11.0))
                .font_weight(FontWeight::BOLD)
                .flex()
                .items_center()
                .justify_center()
                .child(SharedString::from(badge.to_string())),
        );
    }
    let button = div()
        .id(id.clone())
        .occlude()
        .h(px(40.0))
        .px(px(14.0))
        .rounded(px(12.0))
        .border_1()
        .border_color(c.outline_soft)
        .bg(c.surface_1)
        .text_color(c.text)
        .cursor_pointer()
        .flex()
        .items_center()
        .hover(move |s| s.bg(c.surface_2))
        .on_click(move |event, window, cx| on_click(event, window, cx))
        .child(content);
    focus::wire(button, Some(handle), &id, 12.0, theme.focus_ring()).into_any_element()
}

impl DataTable {
    fn filter_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let c = self.theme.colors;
        let ty = self.theme.typography;
        let mut out = Vec::new();
        out.push(
            div()
                .w_full()
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(12.0))
                .text_color(c.muted)
                .child(self.labels.filters.clone())
                .into_any_element(),
        );
        if self.filter_fields.is_empty() {
            out.push(
                div()
                    .text_size(px(13.0))
                    .text_color(c.muted)
                    .child(self.labels.no_filters.clone())
                    .into_any_element(),
            );
            return out;
        }
        let count = self.filter_fields.len();
        let opened = self.filters_opened_at.unwrap_or_else(motion::now);
        let elapsed = motion::now().saturating_duration_since(opened);
        let flow = FlowIn::menu();
        if flow.running(count, elapsed) {
            request_frame(window);
        }
        let fields = self.filter_fields.clone();
        for (ix, (key, field)) in fields.iter().enumerate() {
            let label = self
                .column(key)
                .map(|column| column.label.clone())
                .unwrap_or_else(|| key.clone());
            let pose = flow.pose(ix, count, elapsed);
            let row = div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .opacity(pose.opacity)
                .when(pose.y.abs() > 0.01, |d| d.relative().top(px(pose.y)))
                .child(
                    div()
                        .px(px(4.0))
                        .text_size(px(12.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(c.muted)
                        .child(label),
                )
                .child(div().w_full().child(field.clone()));
            out.push(row.into_any_element());
        }
        out.push(
            div()
                .w_full()
                .flex()
                .justify_end()
                .child(
                    div()
                        .id(ElementId::Name(SharedString::from(format!(
                            "{}-clear-filters",
                            self.id
                        ))))
                        .cursor_pointer()
                        .text_size(px(13.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(c.accent)
                        .hover(move |s| s.text_color(c.text))
                        .on_click({
                            let this = cx.entity();
                            move |_, _, cx| {
                                this.update(cx, |table, cx| table.clear_filters(cx));
                            }
                        })
                        .child(self.labels.clear_filters.clone()),
                )
                .into_any_element(),
        );
        let _ = ty;
        out
    }

    fn skeleton_body(&self, _window: &Window) -> AnyElement {
        let c = self.theme.colors;
        let row_h = self.density.row_height();
        let pad_x = self.density.pad_x();
        let columns = self.visible_columns().len()
            + usize::from(self.selectable)
            + usize::from(self.has_row_actions());
        let rows = self.page_size.clamp(1, 12);
        let mut body = div().flex().flex_col().w_full();
        for _r in 0..rows {
            let mut row = div()
                .w_full()
                .h(px(row_h))
                .flex_none()
                .flex()
                .flex_row()
                .items_center()
                .pl(px(3.0))
                .border_b(px(1.0))
                .border_color(c.outline_soft);
            for column in 0..columns {
                row = row.child(
                    div().flex_1().min_w_0().px(px(pad_x)).child(
                        Skeleton::block(&self.theme, None, px(12.0))
                            .radius(px(6.0))
                            .animation(SkeletonAnimation::Shimmer),
                    ),
                );
                let _ = column;
            }
            body = body.child(row);
        }
        body.into_any_element()
    }

    fn reflow_body(
        &self,
        shown: Vec<usize>,
        factory: RowFactory,
        this: Entity<DataTable>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let mut body = div().flex().flex_col().w_full();
        for (rank, &row_ix) in shown.iter().enumerate() {
            let ctx = factory.ctx(row_ix, rank);
            let key = ctx.id.to_string();
            let row = build_row(ctx, this.clone(), window, cx);
            body = body.child(motion::reflow_item(&self.reflow, key, rank, row));
        }
        motion::reflow_container(self.reflow.clone(), body).into_any_element()
    }

    fn virtual_body(
        &self,
        shown: Vec<usize>,
        factory: RowFactory,
        this: Entity<DataTable>,
        _window: &mut Window,
        _cx: &mut App,
    ) -> AnyElement {
        let shown = Rc::new(shown);
        let row_h = self.density.row_height();
        let list_id = ElementId::Name(SharedString::from(format!("{}-list", self.id)));
        let factory = Rc::new(factory);
        let list =
            crate::VirtualList::new(list_id, shown.len(), row_h, move |range, window, cx| {
                range
                    .map(|ix| {
                        let ctx = factory.ctx(shown[ix], ix);
                        build_row(ctx, this.clone(), window, cx)
                    })
                    .collect()
            })
            .theme(&self.theme)
            .track_scroll(self.scroll.clone())
            .h(px(VIRTUAL_HEIGHT))
            .w_full();
        list.into_any_element()
    }

    fn foot(
        &self,
        total: usize,
        pages: usize,
        this: Entity<DataTable>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let c = self.theme.colors;
        let from = if total == 0 {
            0
        } else {
            self.page * self.page_size + 1
        };
        let to = if total == 0 {
            0
        } else if self.page_size == 0 {
            total
        } else {
            ((self.page + 1) * self.page_size).min(total)
        };
        let range_text = if total == 0 {
            self.labels.zero_results.clone()
        } else {
            fill(
                self.labels.range.as_ref(),
                &[
                    ("from", &from.to_string()),
                    ("to", &to.to_string()),
                    ("total", &total.to_string()),
                ],
            )
        };
        let mut foot = div()
            .w_full()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(16.0))
            .text_size(px(13.0))
            .text_color(c.muted)
            .child(div().whitespace_nowrap().child(range_text))
            .child(div().flex_1());
        if self.page_size > 0 {
            let sizes = self
                .page_sizes
                .iter()
                .copied()
                .chain(std::iter::once(self.page_size))
                .collect::<std::collections::BTreeSet<_>>();
            let items: Vec<MenuItem> = sizes
                .into_iter()
                .map(|size| {
                    let this_size = this.clone();
                    MenuItem::action(
                        SharedString::from(size.to_string()),
                        SharedString::from(size.to_string()),
                    )
                    .checked(size == self.page_size)
                    .on_select(move |_, cx| {
                        this_size.update(cx, |table, cx| {
                            table.set_page_size(size, cx);
                            table.sizes_open = false;
                            cx.notify();
                        });
                    })
                })
                .collect();
            let this_toggle = this.clone();
            let size_id = ElementId::Name(SharedString::from(format!("{}-size", self.id)));
            let size_handle = focus::handle(window, cx, &size_id);
            let size_button = div()
                .id(size_id.clone())
                .occlude()
                .h(px(32.0))
                .px(px(10.0))
                .rounded(px(8.0))
                .border_1()
                .border_color(c.outline_soft)
                .bg(c.surface_1)
                .text_color(c.text)
                .cursor_pointer()
                .flex()
                .items_center()
                .gap(px(4.0))
                .hover(move |s| s.bg(c.surface_2))
                .on_click(move |_, _, cx| {
                    this_toggle.update(cx, |table, cx| {
                        table.sizes_open = !table.sizes_open;
                        cx.notify();
                    });
                })
                .child(div().text_size(px(13.0)).child(self.labels.rows.clone()))
                .child(
                    div()
                        .text_size(px(13.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(SharedString::from(self.page_size.to_string())),
                )
                .child(icon(Icon::ChevronDown, 14.0, c.muted));
            let size_button = focus::wire(
                size_button,
                Some(size_handle),
                &size_id,
                8.0,
                self.theme.focus_ring(),
            );
            let this_dismiss = this.clone();
            let menu = Menu::new(
                SharedString::from(format!("{}-sizes-menu", self.id)),
                &self.theme,
            )
            .trigger(size_button)
            .open(self.sizes_open)
            .density(MenuDensity::Compact)
            .side(Side::Top)
            .align(Align::End)
            .min_width(140.0)
            .max_width(220.0)
            .items(items)
            .on_dismiss(move |_, cx| {
                this_dismiss.update(cx, |table, cx| {
                    table.sizes_open = false;
                    cx.notify();
                });
            });
            foot = foot.child(div().flex().items_center().gap(px(8.0)).child(menu));
        }
        if self.page_size > 0 && pages > 1 {
            let this_pager = this;
            let pager = Pagination::new(
                ElementId::Name(SharedString::from(format!("{}-pager", self.id))),
                &self.theme,
                self.page + 1,
                pages,
            )
            .compact(true)
            .on_change(move |page, _, cx| {
                this_pager.update(cx, |table, cx| table.set_page(page.saturating_sub(1), cx));
            });
            foot = foot.child(pager);
        }
        foot.into_any_element()
    }
}

// ---------------------------------------------------------------------------------------------
// Bulk bar

fn bulk_bar(
    table: &DataTable,
    value: f32,
    this: Entity<DataTable>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let c = table.theme.colors;
    let count = table.selection.len();
    let opacity = bar_visible(value);
    let dy = -BULK_OFFSET * (1.0 - opacity);
    let mut bar = div()
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .right(px(0.0))
        .min_h(px(40.0))
        .py(px(4.0))
        .pl(px(16.0))
        .pr(px(4.0))
        .rounded(px(12.0))
        .bg(c.surface_3)
        .text_color(c.text)
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(8.0))
        .opacity(opacity)
        .when(dy.abs() > 0.01, |d| d.relative().top(px(dy)));
    let mut label = div().flex().items_center().gap(px(4.0));
    label = label.child(
        div()
            .font_weight(FontWeight::BOLD)
            .text_color(c.text)
            .child(table.bulk_count.element(window)),
    );
    label = label.child(div().font_weight(FontWeight::MEDIUM).child(if count == 1 {
        table.labels.selected_one.clone()
    } else {
        table.labels.selected_many.clone()
    }));
    bar = bar.child(label);

    let total = table.filtered_sorted().len();
    let page_ids: Vec<RowId> = table
        .filtered_sorted()
        .iter()
        .skip(table.page * table.page_size)
        .take(if table.page_size == 0 {
            usize::MAX
        } else {
            table.page_size
        })
        .map(|&ix| table.rows[ix].id().clone())
        .collect();
    let page_full = !page_ids.is_empty() && page_ids.iter().all(|id| table.selection.contains(id));
    if page_full && total > count {
        let this_all = this.clone();
        bar = bar.child(
            div()
                .id(ElementId::Name(SharedString::from(format!(
                    "{}-select-all",
                    table.id
                ))))
                .cursor_pointer()
                .text_size(px(13.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(c.text)
                .hover(move |s| s.text_color(c.accent))
                .on_click(move |_, _, cx| {
                    this_all.update(cx, |table, cx| table.select_page_and_more(cx));
                })
                .child(fill(
                    table.labels.select_all.as_ref(),
                    &[("total", &total.to_string())],
                )),
        );
    }
    for action in table.bulk_actions.iter() {
        let this_action = this.clone();
        let action_id = action.id.clone();
        let danger = action.danger;
        let button = div()
            .id(ElementId::Name(SharedString::from(format!(
                "{}-bulk-{}",
                table.id, action.id
            ))))
            .occlude()
            .h(px(32.0))
            .px(px(12.0))
            .rounded(px(8.0))
            .bg(if danger { c.error } else { c.surface_1 })
            .text_color(if danger { c.on_accent } else { c.text })
            .text_size(px(13.0))
            .font_weight(FontWeight::MEDIUM)
            .cursor_pointer()
            .flex()
            .items_center()
            .hover(move |s| s.bg(if danger { c.error } else { c.surface_2 }))
            .on_click(move |_, _, cx| {
                this_action.update(cx, |table, cx| {
                    table.run_bulk_action(&action_id, cx);
                });
            })
            .child(action.label.clone());
        bar = bar.child(button);
    }
    bar = bar.child(div().flex_1());
    let this_close = this;
    let close_id = ElementId::Name(SharedString::from(format!("{}-bulk-close", table.id)));
    let close_handle = focus::handle(window, cx, &close_id);
    let close = div()
        .id(close_id.clone())
        .occlude()
        .size(px(32.0))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(8.0))
        .text_color(c.text)
        .cursor_pointer()
        .hover(move |s| s.bg(c.surface_2))
        .on_click(move |_, _, cx| {
            this_close.update(cx, |table, cx| table.clear_selection(cx));
        })
        .child(icon(Icon::Close, 14.0, c.text));
    let close = focus::wire(
        close,
        Some(close_handle),
        &close_id,
        8.0,
        table.theme.focus_ring(),
    );
    bar = bar.child(close);
    bar.into_any_element()
}
