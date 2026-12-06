//! Snippets of the `data-table` page (compile-checked; see `snippets/mod.rs`).

use gpui::{Context, Entity, prelude::*};
use mk_theme::Theme;
use mk_ui::{DataAction, DataColumn, DataRow, DataSort, DataTable};

use super::Settings;

fn data_table(theme: Theme, cx: &mut Context<Settings>) -> Entity<DataTable> {
    // [data-table]
    let table = cx.new(|cx| {
        DataTable::new("orders", theme, cx)
            .columns([
                DataColumn::new("cliente", "Cliente"),
                DataColumn::new("monto", "Monto").number().end(),
            ])
            .rows([DataRow::new("1").with("cliente", "Ana Gómez").with("monto", 1240.0)])
            .selectable(true)
            .page_size(10)
            .bulk_actions([DataAction::new("archivar", "Archivar")])
            .sort(Some(DataSort::asc("cliente")))
    });
    // [/]
    table
}
