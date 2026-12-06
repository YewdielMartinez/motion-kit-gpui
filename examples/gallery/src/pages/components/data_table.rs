//! data-table page: the web demo's "Equipo" table (`apps/playground/src/demos/data-table/React.tsx`).

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_theme::Theme;
use mk_ui::{
    Checkbox, DataAction, DataColumn, DataOption, DataRow, DataSort, DataTable, DataTableDensity,
    DataValue, Date, SegmentedControl,
};

use crate::app::Gallery;
use crate::pages::P;

const ROLES: [&str; 4] = ["Diseño", "Desarrollo", "Producto", "Datos"];
const TEAMS: [(&str, &str); 3] = [
    ("web", "Web"),
    ("movil", "Móvil"),
    ("plataforma", "Plataforma"),
];
const NAMES: [&str; 12] = [
    "Ana Gómez",
    "Luis Peña",
    "Sofía Ruiz",
    "Tomás Ibáñez",
    "Elena Castro",
    "Diego Mora",
    "María Ibarra",
    "Jorge Salas",
    "Lucía Paredes",
    "Raúl Ochoa",
    "Carmen Vega",
    "Pablo Núñez",
];

#[derive(Clone, Copy, Default)]
struct DataTablePageState {
    density: usize,
    striped: bool,
}

/// The web demo's members table (`React.tsx:38-45`, rows `:62-79`, props `:140-153`).
pub fn build(theme: Theme, cx: &mut Context<DataTable>) -> DataTable {
    let rows = NAMES.iter().enumerate().map(|(i, name)| {
        let date = Date::new(2023 + (i as i32 % 4), ((i * 5) % 12) as u8 + 1, i as u8 + 1)
            .map(DataValue::from)
            .unwrap_or_default();
        DataRow::new(format!("m{i}"))
            .with("nombre", *name)
            .with("rol", ROLES[i % ROLES.len()])
            .with("equipo", TEAMS[i % 3].0)
            .with("proyectos", ((i * 7) % 11) as f64)
            .with("alta", date)
            .with("activo", i % 5 != 3)
    });
    DataTable::new("dt-demo", theme, cx)
        .columns([
            DataColumn::new("nombre", "Nombre").hideable(false),
            DataColumn::new("rol", "Rol"),
            DataColumn::new("equipo", "Equipo")
                .select(TEAMS.iter().map(|(v, l)| DataOption::new(*v, *l))),
            DataColumn::new("proyectos", "Proyectos").number(),
            DataColumn::new("alta", "Alta").date(),
            DataColumn::new("activo", "Activo").boolean(),
        ])
        .rows(rows)
        .caption("Equipo")
        .selectable(true)
        .page_size(5)
        .page_sizes([5, 10])
        .search_placeholder("Buscar persona…")
        .bulk_actions([DataAction::new("desactivar", "Desactivar")])
        .actions([
            DataAction::new("archivar", "Archivar"),
            DataAction::new("eliminar", "Eliminar").danger(true),
        ])
        .sort(Some(DataSort::asc("nombre")))
        .empty("Nadie en el equipo", "Cuando haya filas, aparecerán aquí.")
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let st = *g.state::<DataTablePageState>();
    let table = g.demo.data_table.clone();
    let lead = p.tr(
        "Tabla con cabecera ordenable, búsqueda, filtros por columna, selección con barra de acciones masivas, paginación y filas virtualizadas. Al ordenar o filtrar las filas se deslizan a su sitio (FLIP 0,62 s); la casilla pulsa 0,8→1 en 0,35 s y su marca se dibuja en 0,3 s.",
        "Table with sortable headers, search, per-column filters, selection with a bulk-action bar, pagination and virtualized rows. Sorting or filtering glides the rows to their place (FLIP 0.62 s); the checkbox pops 0.8→1 in 0.35 s and its tick draws in 0.3 s.",
    );

    let density = {
        let (this, table) = (p.this.clone(), table.clone());
        SegmentedControl::new("dt-density", &p.t, ["compact", "regular", "spacious"])
            .compact(true)
            .selected(st.density.min(2))
            .on_change(move |ix, _, cx| {
                let d = match ix {
                    0 => DataTableDensity::Compact,
                    2 => DataTableDensity::Spacious,
                    _ => DataTableDensity::Regular,
                };
                table.update(cx, |t, cx| t.set_density(d, cx));
                this.update(cx, |g, cx| {
                    g.state::<DataTablePageState>().density = ix;
                    cx.notify();
                });
            })
    };
    let striped = {
        let (this, table) = (p.this.clone(), table.clone());
        Checkbox::new("dt-striped", &p.t)
            .label("striped")
            .checked(st.striped)
            .on_change(move |on, _, cx| {
                table.update(cx, |t, cx| t.set_striped(on, cx));
                this.update(cx, |g, cx| {
                    g.state::<DataTablePageState>().striped = on;
                    cx.notify();
                });
            })
    };

    let live = div()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(
            p.row(16.0)
                .items_center()
                .child(density)
                .child(striped),
        )
        .child(table)
        .child(p.caption(p.tr(
            "Teclado con foco en la tabla: ↑/↓ Inicio/Fin mueven la fila, Espacio la elige, Mayús+Espacio el rango, RePág/AvPág cambian de página, Esc limpia la selección.",
            "Keyboard with focus in the table: ↑/↓ Home/End move the row, Space picks it, Shift+Space the range, PageUp/PageDown change page, Esc clears the selection.",
        )));

    p.section_page(
        lead,
        vec![p.example(p.tr("Equipo", "Team"), None, live, Some("data-table"))],
    )
}
