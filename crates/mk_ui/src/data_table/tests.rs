use std::time::Duration;

use gpui::{
    Context, Entity, IntoElement, ParentElement, Render, SharedString, Styled, Window, div, px,
};
use mk_theme::Theme;

use super::*;
use crate::motion::testing::{
    FrameProbe, assert_idle, freeze_clock, reduced_motion_override, render_frame, settle,
};
use crate::testing::{open_window, press};

fn rows() -> Vec<DataRow> {
    vec![
        DataRow::new("a")
            .with("cliente", "Ana Gómez")
            .with("monto", 1240.0)
            .with("estado", "nuevo")
            .with("pagado", true),
        DataRow::new("b")
            .with("cliente", "Luis Peña")
            .with("monto", 320.0)
            .with("estado", "enviado")
            .with("pagado", false),
        DataRow::new("c")
            .with("cliente", "Sofía Ruiz")
            .with("monto", 980.0)
            .with("estado", "entregado")
            .with("pagado", true),
    ]
}

fn columns() -> Vec<DataColumn> {
    vec![
        DataColumn::new("cliente", "Cliente"),
        DataColumn::new("monto", "Monto").number(),
        DataColumn::new("estado", "Estado").select([
            DataOption::new("nuevo", "Nuevo"),
            DataOption::new("enviado", "Enviado"),
            DataOption::new("entregado", "Entregado"),
        ]),
        DataColumn::new("pagado", "Pagado").boolean(),
    ]
}

fn make(cx: &mut gpui::TestAppContext) -> Entity<DataTable> {
    cx.new(|cx| {
        DataTable::new("dt-test", Theme::dark(), cx)
            .columns(columns())
            .rows(rows())
            .selectable(true)
            .page_size(2)
    })
}

struct TableHost {
    table: Entity<DataTable>,
}

impl Render for TableHost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().w(px(900.0)).h(px(620.0)).child(self.table.clone())
    }
}

fn focus_table(vcx: &mut gpui::VisualTestContext, table: &Entity<DataTable>) {
    vcx.update(|window, cx| {
        let focus = table.read(cx).focus_handle();
        window.focus(&focus);
    });
}

#[test]
fn timings_match_the_web() {
    assert_eq!(CHECK_POP_DURATION, Duration::from_millis(350));
    assert_eq!(CHECK_WIPE_DURATION, Duration::from_millis(300));
    assert_eq!(BULK_ENTER_DURATION, Duration::from_millis(350));
    assert_eq!(BULK_EXIT_DURATION, Duration::from_millis(220));
    assert_eq!(BULK_COUNT_DURATION, Duration::from_millis(300));
    assert_eq!(ROW_FLIP_DURATION, Duration::from_millis(620));
    assert_eq!(ROW_ENTER_DURATION, Duration::from_millis(300));
    assert_eq!(ROW_ENTER_DELAY, Duration::from_millis(100));
    assert_eq!(SORT_ARROW_DURATION, Duration::from_millis(300));
    assert_eq!(PAGE_SLIDE_DURATION, Duration::from_millis(320));
    assert_eq!(PAGE_SLIDE_STAGGER, Duration::from_millis(15));
    assert_eq!(ROW_HEIGHT_REGULAR, 48.0);
    assert_eq!(ROW_HEIGHT_COMPACT, 36.0);
    assert_eq!(ROW_HEIGHT_SPACIOUS, 60.0);
}

#[test]
fn sort_cycles_and_orders_rows() {
    let mut app = gpui::TestAppContext::single();
    let table = make(&mut app);
    app.update(|cx| {
        table.update(cx, |table, cx| {
            table.cycle_sort("monto", cx);
            table.cycle_sort("monto", cx);
        });
    });
    let (sort, order): (Option<DataSort>, Vec<RowId>) = app.read(|cx| {
        let table = table.read(cx);
        let sort = table.sort_value();
        let order = table
            .filtered_sorted()
            .into_iter()
            .map(|ix| table.rows[ix].id().clone())
            .collect();
        (sort, order)
    });
    assert_eq!(sort, Some(DataSort::new("monto", SortDirection::Desc)));
    assert_eq!(
        order,
        vec![RowId::from("a"), RowId::from("c"), RowId::from("b")]
    );
    app.update(|cx| {
        table.update(cx, |table, cx| table.cycle_sort("monto", cx));
    });
    assert_eq!(app.read(|cx| table.read(cx).sort_value()), None);
}

#[test]
fn search_and_filter_narrow_the_results() {
    let mut app = gpui::TestAppContext::single();
    let table = make(&mut app);
    app.update(|cx| {
        table.update(cx, |table, cx| table.set_query("ana", cx));
    });
    assert_eq!(app.read(|cx| table.read(cx).result_count()), 1);
    app.update(|cx| {
        table.update(cx, |table, cx| {
            table.set_query("", cx);
            table.set_filter("estado", "enviado", cx);
        });
    });
    assert_eq!(app.read(|cx| table.read(cx).result_count()), 1);
    assert_eq!(
        app.read(|cx| table.read(cx).filters_value().to_vec()),
        vec![(SharedString::from("estado"), SharedString::from("enviado"))]
    );
}

#[test]
fn pagination_clamps_and_moves_rows() {
    let mut app = gpui::TestAppContext::single();
    let table = make(&mut app);
    assert_eq!(app.read(|cx| table.read(cx).page_count()), 2);
    app.update(|cx| {
        table.update(cx, |table, cx| table.set_page(1, cx));
    });
    assert_eq!(app.read(|cx| table.read(cx).page()), 1);
    assert_eq!(app.read(|cx| table.read(cx).page_count()), 2);
}

#[gpui::test]
fn keyboard_moves_and_selects(cx: &mut gpui::TestAppContext) {
    let _r = reduced_motion_override(false);
    let _clock = freeze_clock();
    let table = make(cx);
    let (_, vcx) = open_window(cx, {
        let table = table.clone();
        move |_, _| TableHost { table }
    });
    assert_idle(vcx);
    focus_table(vcx, &table);

    press(vcx, "down");
    press(vcx, "space");
    assert_eq!(
        vcx.read(|cx| table.read(cx).selection()),
        vec![RowId::from("b")]
    );
    press(vcx, "space");
    assert!(vcx.read(|cx| table.read(cx).selection()).is_empty());
    settle(vcx);
    assert_idle(vcx);
}

#[gpui::test]
fn sort_requests_frames_and_settles_idle(cx: &mut gpui::TestAppContext) {
    let _r = reduced_motion_override(false);
    let _clock = freeze_clock();
    let table = make(cx);
    let (_, vcx) = open_window(cx, {
        let table = table.clone();
        move |_, _| TableHost { table }
    });
    assert_idle(vcx);
    table.update(vcx, |table, cx| table.cycle_sort("monto", cx));
    let probe = FrameProbe::start();
    render_frame(vcx);
    assert!(probe.requested() > 0, "the row FLIP should ask for frames");
    settle(vcx);
    assert_idle(vcx);
}

#[gpui::test]
fn reduced_motion_is_instant_and_idle(cx: &mut gpui::TestAppContext) {
    let _r = reduced_motion_override(true);
    let _clock = freeze_clock();
    let table = make(cx);
    let (_, vcx) = open_window(cx, {
        let table = table.clone();
        move |_, _| TableHost { table }
    });
    assert_idle(vcx);
    table.update(vcx, |table, cx| table.cycle_sort("monto", cx));
    let probe = FrameProbe::start();
    render_frame(vcx);
    probe.assert_none("DataTable under reduced motion");
    assert_idle(vcx);
}
