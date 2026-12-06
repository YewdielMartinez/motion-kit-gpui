//! `DataTable`: a sortable, searchable, filterable table with selectable rows, bulk actions,
//! pagination and virtualized rows.
//!
//! Ported from `components/data-table/` (web). The toolbar is the web one: a 40 px search on
//! `surface_3`, 12 px tool buttons with an accent count, then the table on a 20 px panel with a
//! muted header, 3 rem rows on hairlines and chosen rows softly tinted with an accent edge. Sorting
//! glides the rows to their new place with the kit's FLIP (620 ms, `data-table/engine.ts:965-972`)
//! while the header arrow turns in 300 ms `SWATCH` (`data-table.css:312-330`); the checkbox pops
//! `0.8 -> 1` in 350 ms `CLICK` and its tick draws in 300 ms `WIPE` (`engine.ts:673-675`); choosing
//! rows brings the bulk bar down from `-8 px` in 350 ms `POP` (`:936`) with a count that rolls
//! (`:921`).
//!
//! Rows are virtualized through [`VirtualList`](crate::VirtualList) when a page holds more than
//! [`VIRTUALIZE_ABOVE`] rows (or all rows are shown at once); ordinary pages use the FLIP reflow so
//! ordering and filtering keep the web's row glide. Everything follows the motion rules of the
//! crate: time from [`motion::now`], frames only while something runs (0 frames at rest) and the
//! final state at once under reduced motion.
//!
//! Keyboard (focus in the table): `Up` / `Down` / `Home` / `End` move the active row, `Space`
//! toggles it, `Shift+Space` selects the range from the anchor, `PageUp` / `PageDown` change the
//! page and `Esc` clears the selection. The search field, the tool buttons, the row menus and the
//! pagination keep their own keyboard handling.
//!
//! Not ported from the web: the stacked-card `reflow` layout, the swipe row actions and the drag
//! handle to reorder rows (the same data can be reordered through `set_rows`). Filters are one
//! "contains" field per column instead of the full `filter-builder` panel.
//!
//! ```ignore
//! let table = cx.new(|cx| {
//!     DataTable::new("orders", theme, cx)
//!         .columns([
//!             DataColumn::new("cliente", "Cliente"),
//!             DataColumn::new("monto", "Monto").number().end(),
//!         ])
//!         .rows([
//!             DataRow::new("1").with("cliente", "Ana Gómez").with("monto", 1240.0),
//!         ])
//!         .selectable(true)
//!         .page_size(10)
//! });
//! ```

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::ops::Range;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, Context, Entity, EventEmitter, FocusHandle, KeyDownEvent, SharedString,
    Subscription, Window, prelude::*,
};
use mk_theme::{Theme, motion::ease};

use crate::dates::{Date, month_name_short};
use crate::list::UniformListScrollHandle;
use crate::motion::{self, ReflowEnter, ReflowState, RollingText, Tween};
use crate::text_field::{TextField, TextFieldEvent};

mod render;

#[cfg(test)]
mod tests;

// ---------------------------------------------------------------------------------------------
// Web measurements and timings

/// Regular row height (`--mk-dt-row-height: 3rem`, `data-table.css:190`).
pub const ROW_HEIGHT_REGULAR: f32 = 48.0;
/// Compact row (`2.25rem`, `data-table.css:223-233`).
pub const ROW_HEIGHT_COMPACT: f32 = 36.0;
/// Spacious row (`3.75rem`, `data-table.css:235-245`).
pub const ROW_HEIGHT_SPACIOUS: f32 = 60.0;
/// Regular header (`2.75rem`, `data-table.css:210`).
pub const HEAD_HEIGHT_REGULAR: f32 = 44.0;
/// Compact header (`2.25rem`, `data-table.css:227`).
pub const HEAD_HEIGHT_COMPACT: f32 = 36.0;
/// Spacious header (`3.25rem`, `data-table.css:239`).
pub const HEAD_HEIGHT_SPACIOUS: f32 = 52.0;

/// The checkbox's `0.8 -> 1` pop (`engine.ts:673`).
pub const CHECK_POP_DURATION: Duration = Duration::from_millis(350);
/// The check stroke's `stroke-dashoffset` wipe (`engine.ts:675`).
pub const CHECK_WIPE_DURATION: Duration = Duration::from_millis(300);
/// The bulk bar drops in from `y: -8` in `0.35 s` `POP` (`engine.ts:936`).
pub const BULK_ENTER_DURATION: Duration = Duration::from_millis(350);
/// The bulk bar leaves in `0.22 s` `power2.in` (`engine.ts:938`).
pub const BULK_EXIT_DURATION: Duration = Duration::from_millis(220);
/// The `-8 px` the bulk bar travels (`engine.ts:936`).
pub const BULK_OFFSET: f32 = 8.0;
/// The selected count rolls with `rollDigits(…, 0.3)` (`engine.ts:921`).
pub const BULK_COUNT_DURATION: Duration = Duration::from_millis(300);
/// FLIP travel of rows (`TIMING.layoutTravel`, `engine.ts:970`).
pub const ROW_FLIP_DURATION: Duration = crate::motion::REFLOW_DURATION;
/// A new row fades in after `0.1 s` in `0.3 s` `power1.out` (`engine.ts:972`).
pub const ROW_ENTER_DURATION: Duration = Duration::from_millis(300);
/// The `0.1 s` delay of the row entrance (`engine.ts:972`).
pub const ROW_ENTER_DELAY: Duration = Duration::from_millis(100);
/// A page change slides rows from `±24 px` in `0.32 s`, 15 ms apart (`engine.ts:985-986`).
pub const PAGE_SLIDE_DURATION: Duration = Duration::from_millis(320);
/// The gap between the sliding rows (`engine.ts:986`).
pub const PAGE_SLIDE_STAGGER: Duration = Duration::from_millis(15);
/// The `±24 px` of the page slide (`engine.ts:985`).
pub const PAGE_SLIDE_OFFSET: f32 = 24.0;
/// The header arrow's turn (`transition: transform 0.3 s cubic-bezier(.38,.49,0,1.5)`,
/// `data-table.css:312-318`; `SWATCH`).
pub const SORT_ARROW_DURATION: Duration = Duration::from_millis(300);
/// A column entering/leaving settles in `0.3 s` (`engine.ts:1467-1468`).
pub const COLUMN_FADE_DURATION: Duration = Duration::from_millis(300);
/// From this many rows in one page the body switches to [`VirtualList`](crate::VirtualList).
pub const VIRTUALIZE_ABOVE: usize = 120;
/// Height of the virtualized viewport (`10` regular rows).
pub const VIRTUAL_HEIGHT: f32 = 480.0;

// ---------------------------------------------------------------------------------------------
// Values

/// A row's id: the web `RowId` (`string | number`), written as text here.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RowId(SharedString);

impl RowId {
    pub fn new(id: impl Into<SharedString>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        self.0.as_ref()
    }
}

impl fmt::Display for RowId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl From<&str> for RowId {
    fn from(value: &str) -> Self {
        Self(SharedString::from(value.to_string()))
    }
}

impl From<String> for RowId {
    fn from(value: String) -> Self {
        Self(SharedString::from(value))
    }
}

impl From<SharedString> for RowId {
    fn from(value: SharedString) -> Self {
        Self(value)
    }
}

macro_rules! row_id_from_int {
    ($($ty:ty),* $(,)?) => {
        $(
            impl From<$ty> for RowId {
                fn from(value: $ty) -> Self {
                    Self(value.to_string().into())
                }
            }
        )*
    };
}

row_id_from_int!(i32, u32, i64, u64, usize, isize);

/// One cell's value. Numbers and dates sort as themselves, booleans as booleans and the rest as
/// accent-insensitive text (`data-table/engine.ts:474-482`).
#[derive(Clone, Debug, Default, PartialEq)]
pub enum DataValue {
    Text(SharedString),
    Number(f64),
    Bool(bool),
    Date(Date),
    #[default]
    Empty,
}

const EMPTY_VALUE: DataValue = DataValue::Empty;

impl DataValue {
    pub fn is_empty(&self) -> bool {
        match self {
            Self::Empty => true,
            Self::Text(text) => text.is_empty(),
            _ => false,
        }
    }

    pub fn text(&self) -> SharedString {
        match self {
            Self::Text(text) => text.clone(),
            Self::Number(number) => SharedString::from(format_number(*number)),
            Self::Bool(value) => SharedString::from(if *value { "true" } else { "false" }),
            Self::Date(date) => SharedString::from(date.day_key()),
            Self::Empty => SharedString::default(),
        }
    }
}

impl From<&str> for DataValue {
    fn from(value: &str) -> Self {
        Self::Text(SharedString::from(value.to_string()))
    }
}

impl From<String> for DataValue {
    fn from(value: String) -> Self {
        Self::Text(value.into())
    }
}

impl From<SharedString> for DataValue {
    fn from(value: SharedString) -> Self {
        Self::Text(value)
    }
}

impl From<bool> for DataValue {
    fn from(value: bool) -> Self {
        Self::Bool(value)
    }
}

impl From<Date> for DataValue {
    fn from(value: Date) -> Self {
        Self::Date(value)
    }
}

macro_rules! value_from_number {
    ($($ty:ty),* $(,)?) => {
        $(
            impl From<$ty> for DataValue {
                fn from(value: $ty) -> Self {
                    Self::Number(value as f64)
                }
            }
        )*
    };
}

value_from_number!(i32, u32, i64, u64, usize, isize, f32, f64);

/// One row: an id plus the cells by column key.
#[derive(Clone, Debug)]
pub struct DataRow {
    id: RowId,
    values: HashMap<SharedString, DataValue>,
}

impl DataRow {
    pub fn new(id: impl Into<RowId>) -> Self {
        Self {
            id: id.into(),
            values: HashMap::new(),
        }
    }

    pub fn with(mut self, key: impl Into<SharedString>, value: impl Into<DataValue>) -> Self {
        self.values.insert(key.into(), value.into());
        self
    }

    pub fn set(&mut self, key: impl Into<SharedString>, value: impl Into<DataValue>) {
        self.values.insert(key.into(), value.into());
    }

    pub fn id(&self) -> &RowId {
        &self.id
    }

    pub fn value(&self, key: &str) -> &DataValue {
        self.values.get(key).unwrap_or(&EMPTY_VALUE)
    }

    pub fn get(&self, key: &str) -> Option<&DataValue> {
        self.values.get(key)
    }
}

/// How a column sorts, filters and writes its cells (`DataColumnType` in the web).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DataColumnType {
    #[default]
    Text,
    Number,
    Date,
    Boolean,
    Select,
}

/// One choice of a `select` column.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataOption {
    pub value: SharedString,
    pub label: SharedString,
}

impl DataOption {
    pub fn new(value: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
        }
    }
}

/// Column text alignment (`data-align`); numbers default to the end (`engine.ts:701`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColumnAlign {
    #[default]
    Start,
    Center,
    End,
}

type FormatFn = Rc<dyn Fn(&DataValue, &DataRow) -> SharedString>;
type RenderCellFn = Rc<dyn Fn(&DataValue, &DataRow, &Theme) -> AnyElement>;

/// One column.
#[derive(Clone)]
pub struct DataColumn {
    pub(super) key: SharedString,
    pub(super) label: SharedString,
    pub(super) kind: DataColumnType,
    pub(super) options: Vec<DataOption>,
    pub(super) sortable: bool,
    pub(super) filterable: bool,
    pub(super) searchable: bool,
    pub(super) hidden: bool,
    pub(super) hideable: bool,
    pub(super) align: ColumnAlign,
    pub(super) width: Option<f32>,
    pub(super) format: Option<FormatFn>,
    pub(super) render: Option<RenderCellFn>,
}

impl DataColumn {
    pub fn new(key: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            kind: DataColumnType::Text,
            options: Vec::new(),
            sortable: true,
            filterable: true,
            searchable: true,
            hidden: false,
            hideable: true,
            align: ColumnAlign::Start,
            width: None,
            format: None,
            render: None,
        }
    }

    pub fn kind(mut self, kind: DataColumnType) -> Self {
        self.kind = kind;
        self.align = if kind == DataColumnType::Number {
            ColumnAlign::End
        } else {
            ColumnAlign::Start
        };
        self
    }

    pub fn number(self) -> Self {
        self.kind(DataColumnType::Number)
    }

    pub fn date(self) -> Self {
        self.kind(DataColumnType::Date)
    }

    pub fn boolean(self) -> Self {
        self.kind(DataColumnType::Boolean)
    }

    pub fn select(mut self, options: impl IntoIterator<Item = DataOption>) -> Self {
        self.kind = DataColumnType::Select;
        self.options = options.into_iter().collect();
        self
    }

    pub fn options(mut self, options: impl IntoIterator<Item = DataOption>) -> Self {
        self.options = options.into_iter().collect();
        self
    }

    pub fn sortable(mut self, sortable: bool) -> Self {
        self.sortable = sortable;
        self
    }

    pub fn filterable(mut self, filterable: bool) -> Self {
        self.filterable = filterable;
        self
    }

    pub fn searchable(mut self, searchable: bool) -> Self {
        self.searchable = searchable;
        self
    }

    /// Starts hidden (it can be shown from the columns menu).
    pub fn hidden(mut self, hidden: bool) -> Self {
        self.hidden = hidden;
        self
    }

    pub fn hideable(mut self, hideable: bool) -> Self {
        self.hideable = hideable;
        self
    }

    pub fn align(mut self, align: ColumnAlign) -> Self {
        self.align = align;
        self
    }

    pub fn start(self) -> Self {
        self.align(ColumnAlign::Start)
    }

    pub fn center(self) -> Self {
        self.align(ColumnAlign::Center)
    }

    pub fn end(self) -> Self {
        self.align(ColumnAlign::End)
    }

    /// A fixed width in px (no width lets the column share the free space with the others).
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width.max(24.0));
        self
    }

    /// The cell's text (the default formats numbers and dates, writes «Sí»/«No» and the option's
    /// label, `engine.ts:449-467`).
    pub fn format(
        mut self,
        format: impl Fn(&DataValue, &DataRow) -> SharedString + 'static,
    ) -> Self {
        self.format = Some(Rc::new(format));
        self
    }

    /// Draw the cell yourself. The element is recreated on every draw.
    pub fn render(
        mut self,
        render: impl Fn(&DataValue, &DataRow, &Theme) -> AnyElement + 'static,
    ) -> Self {
        self.render = Some(Rc::new(render));
        self
    }

    pub fn key(&self) -> &str {
        self.key.as_ref()
    }

    pub fn label(&self) -> &str {
        self.label.as_ref()
    }

    pub fn is_hidden(&self) -> bool {
        self.hidden
    }
}

/// One action of a row menu or of the bulk bar (`{ id, label, danger }`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataAction {
    pub id: SharedString,
    pub label: SharedString,
    pub danger: bool,
}

impl DataAction {
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            danger: false,
        }
    }

    pub fn danger(mut self, danger: bool) -> Self {
        self.danger = danger;
        self
    }
}

/// A column order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SortDirection {
    #[default]
    Asc,
    Desc,
}

/// The current order (`{ key, direction }`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataSort {
    pub key: SharedString,
    pub direction: SortDirection,
}

impl DataSort {
    pub fn new(key: impl Into<SharedString>, direction: SortDirection) -> Self {
        Self {
            key: key.into(),
            direction,
        }
    }

    pub fn asc(key: impl Into<SharedString>) -> Self {
        Self::new(key, SortDirection::Asc)
    }

    pub fn desc(key: impl Into<SharedString>) -> Self {
        Self::new(key, SortDirection::Desc)
    }
}

/// Row and header height (`data-density`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DataTableDensity {
    Compact,
    #[default]
    Regular,
    Spacious,
}

impl DataTableDensity {
    fn row_height(self) -> f32 {
        match self {
            Self::Compact => ROW_HEIGHT_COMPACT,
            Self::Regular => ROW_HEIGHT_REGULAR,
            Self::Spacious => ROW_HEIGHT_SPACIOUS,
        }
    }

    fn head_height(self) -> f32 {
        match self {
            Self::Compact => HEAD_HEIGHT_COMPACT,
            Self::Regular => HEAD_HEIGHT_REGULAR,
            Self::Spacious => HEAD_HEIGHT_SPACIOUS,
        }
    }

    fn pad_x(self) -> f32 {
        match self {
            Self::Compact => 12.0,
            Self::Regular => 16.0,
            Self::Spacious => 20.0,
        }
    }
}

/// The fixed texts of the table (Spanish by default, as on the web).
#[derive(Clone, Debug)]
pub struct DataTableLabels {
    pub search: SharedString,
    pub search_placeholder: SharedString,
    pub filters: SharedString,
    pub columns: SharedString,
    pub columns_title: SharedString,
    pub clear_filters: SharedString,
    pub table: SharedString,
    pub rows: SharedString,
    pub rows_per_page: SharedString,
    pub pages: SharedString,
    pub previous_page: SharedString,
    pub next_page: SharedString,
    pub bulk_actions: SharedString,
    pub clear_selection: SharedString,
    pub select_page: SharedString,
    pub select_row: SharedString,
    pub actions: SharedString,
    pub row_actions: SharedString,
    pub row_menu: SharedString,
    pub yes: SharedString,
    pub no: SharedString,
    pub no_results: SharedString,
    pub no_results_hint: SharedString,
    pub clear_all: SharedString,
    pub no_data: SharedString,
    pub no_data_hint: SharedString,
    pub range: SharedString,
    pub zero_results: SharedString,
    pub page_of: SharedString,
    pub selected_one: SharedString,
    pub selected_many: SharedString,
    pub select_all: SharedString,
    pub filter_contains: SharedString,
    pub no_filters: SharedString,
}

impl Default for DataTableLabels {
    fn default() -> Self {
        Self {
            search: "Buscar en la tabla".into(),
            search_placeholder: "Buscar…".into(),
            filters: "Filtros".into(),
            columns: "Columnas".into(),
            columns_title: "Columnas visibles".into(),
            clear_filters: "Quitar filtros".into(),
            table: "Tabla".into(),
            rows: "Filas".into(),
            rows_per_page: "Filas por página".into(),
            pages: "Páginas".into(),
            previous_page: "Página anterior".into(),
            next_page: "Página siguiente".into(),
            bulk_actions: "Acciones de la selección".into(),
            clear_selection: "Quitar la selección".into(),
            select_page: "Seleccionar la página".into(),
            select_row: "Seleccionar {name}".into(),
            actions: "Acciones".into(),
            row_actions: "Acciones de {name}".into(),
            row_menu: "Acciones de la fila".into(),
            yes: "Sí".into(),
            no: "No".into(),
            no_results: "Sin resultados".into(),
            no_results_hint: "Prueba con otra búsqueda o quita los filtros.".into(),
            clear_all: "Limpiar búsqueda y filtros".into(),
            no_data: "Sin datos todavía".into(),
            no_data_hint: "Cuando haya filas, aparecerán aquí.".into(),
            range: "{from}–{to} de {total}".into(),
            zero_results: "0 resultados".into(),
            page_of: "{page} / {pages}".into(),
            selected_one: "seleccionada".into(),
            selected_many: "seleccionadas".into(),
            select_all: "Seleccionar las {total}".into(),
            filter_contains: "Contiene…".into(),
            no_filters: "No hay columnas que filtrar".into(),
        }
    }
}

fn fill(template: &str, values: &[(&str, &str)]) -> SharedString {
    let mut text = template.to_string();
    for (key, value) in values {
        text = text.replace(&format!("{{{key}}}"), value);
    }
    SharedString::from(text)
}

// ---------------------------------------------------------------------------------------------
// Events

/// What a [`DataTable`] tells its owner.
#[derive(Clone, Debug, PartialEq)]
pub enum DataTableEvent {
    SortChanged(Option<DataSort>),
    SelectionChanged(Vec<RowId>),
    PageChanged(usize),
    FilterChanged {
        query: String,
        filters: Vec<(SharedString, SharedString)>,
    },
    Action {
        action: SharedString,
        row: RowId,
    },
    BulkAction {
        action: SharedString,
        rows: Vec<RowId>,
    },
}

// ---------------------------------------------------------------------------------------------
// The table

type SelectionFn = Rc<dyn Fn(&[RowId]) + 'static>;
type SortFn = Rc<dyn Fn(Option<DataSort>) + 'static>;
type PageFn = Rc<dyn Fn(usize) + 'static>;
type FilterFn = Rc<dyn Fn(&[(SharedString, SharedString)], &str) + 'static>;
type ActionFn = Rc<dyn Fn(&str, &RowId) + 'static>;
type BulkFn = Rc<dyn Fn(&str, &[RowId]) + 'static>;

/// The data table entity. See the [module docs](self).
pub struct DataTable {
    id: SharedString,
    theme: Theme,
    labels: DataTableLabels,
    caption: SharedString,
    columns: Rc<Vec<DataColumn>>,
    rows: Rc<Vec<DataRow>>,
    hidden: HashSet<SharedString>,
    sort: Option<DataSort>,
    query: String,
    filters: Vec<(SharedString, SharedString)>,
    page: usize,
    page_size: usize,
    page_sizes: Vec<usize>,
    selection: HashSet<RowId>,
    anchor: Option<RowId>,
    active: Option<RowId>,
    loading: bool,
    selectable: bool,
    show_search: bool,
    search_placeholder: Option<SharedString>,
    search_placeholder_current: SharedString,
    show_filters: bool,
    show_columns_menu: bool,
    actions: Rc<Vec<DataAction>>,
    bulk_actions: Rc<Vec<DataAction>>,
    density: DataTableDensity,
    striped: bool,
    dividers: bool,
    empty_title: Option<SharedString>,
    empty_description: Option<SharedString>,
    focus: FocusHandle,
    search: Entity<TextField>,
    _search_sub: Option<Subscription>,
    filter_fields: Vec<(SharedString, Entity<TextField>)>,
    filter_subs: Vec<Subscription>,
    filters_open: bool,
    filters_opened_at: Option<Instant>,
    columns_open: bool,
    sizes_open: bool,
    menu_row: Option<RowId>,
    scroll: UniformListScrollHandle,
    reflow: Rc<RefCell<ReflowState>>,
    sort_angle: Tween<f32>,
    bulk: Tween<f32>,
    bulk_count: RollingText,
    page_started: Option<Instant>,
    page_dir: i32,
    last_page: usize,
    on_selection_change: Option<SelectionFn>,
    on_sort_change: Option<SortFn>,
    on_page_change: Option<PageFn>,
    on_filter_change: Option<FilterFn>,
    on_action: Option<ActionFn>,
    on_bulk_action: Option<BulkFn>,
}

impl EventEmitter<DataTableEvent> for DataTable {}

impl DataTable {
    pub fn new(id: impl Into<SharedString>, theme: Theme, cx: &mut Context<Self>) -> Self {
        let labels = DataTableLabels::default();
        let search = cx.new(|cx| {
            TextField::new(theme, cx)
                .bare()
                .font_size(14.0)
                .placeholder(labels.search_placeholder.clone())
        });
        let search_entity = search.clone();
        let search_sub = cx.subscribe(&search, move |this, _field, event: &TextFieldEvent, cx| {
            if matches!(event, TextFieldEvent::Changed) {
                let text = search_entity.read(cx).text().to_string();
                this.set_query_text(text, cx);
            }
        });
        let focus = cx.focus_handle().tab_index(0).tab_stop(true);
        let mut reflow = ReflowState::new();
        reflow.set_travel(ROW_FLIP_DURATION, crate::motion::REFLOW_EASE);
        reflow.set_enter(ReflowEnter::Pop {
            scale: 1.0,
            duration: ROW_ENTER_DURATION,
            delay: ROW_ENTER_DELAY,
            stagger: Duration::ZERO,
            ease: crate::motion::gsap::POWER1_OUT,
        });
        let search_placeholder_current = labels.search_placeholder.clone();
        Self {
            id: id.into(),
            theme,
            labels,
            caption: "Tabla".into(),
            columns: Rc::new(Vec::new()),
            rows: Rc::new(Vec::new()),
            hidden: HashSet::new(),
            sort: None,
            query: String::new(),
            filters: Vec::new(),
            page: 0,
            page_size: 10,
            page_sizes: vec![10, 25, 50],
            selection: HashSet::new(),
            anchor: None,
            active: None,
            loading: false,
            selectable: false,
            show_search: true,
            search_placeholder: None,
            search_placeholder_current,
            show_filters: true,
            show_columns_menu: true,
            actions: Rc::new(Vec::new()),
            bulk_actions: Rc::new(Vec::new()),
            density: DataTableDensity::Regular,
            striped: false,
            dividers: true,
            empty_title: None,
            empty_description: None,
            focus,
            search,
            _search_sub: Some(search_sub),
            filter_fields: Vec::new(),
            filter_subs: Vec::new(),
            filters_open: false,
            filters_opened_at: None,
            columns_open: false,
            sizes_open: false,
            menu_row: None,
            scroll: UniformListScrollHandle::new(),
            reflow: Rc::new(RefCell::new(reflow)),
            sort_angle: Tween::new(0.0),
            bulk: Tween::new(0.0),
            bulk_count: RollingText::new("0")
                .duration(BULK_COUNT_DURATION)
                .stagger(Duration::from_millis(30)),
            page_started: None,
            page_dir: 1,
            last_page: 0,
            on_selection_change: None,
            on_sort_change: None,
            on_page_change: None,
            on_filter_change: None,
            on_action: None,
            on_bulk_action: None,
        }
    }

    // ----- builders ------------------------------------------------------------------------

    pub fn columns(mut self, columns: impl IntoIterator<Item = DataColumn>) -> Self {
        let columns: Vec<DataColumn> = columns.into_iter().collect();
        self.hidden = columns
            .iter()
            .filter(|column| column.hidden)
            .map(|column| column.key.clone())
            .collect();
        self.columns = Rc::new(columns);
        self.filter_fields.clear();
        self.filter_subs.clear();
        self.filters.clear();
        self
    }

    pub fn rows(mut self, rows: impl IntoIterator<Item = DataRow>) -> Self {
        self.rows = Rc::new(rows.into_iter().collect());
        self
    }

    pub fn caption(mut self, caption: impl Into<SharedString>) -> Self {
        self.caption = caption.into();
        self
    }

    pub fn selectable(mut self, selectable: bool) -> Self {
        self.selectable = selectable;
        self
    }

    pub fn search(mut self, search: bool) -> Self {
        self.show_search = search;
        self
    }

    pub fn search_placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.search_placeholder = Some(placeholder.into());
        self
    }

    pub fn filters(mut self, filters: bool) -> Self {
        self.show_filters = filters;
        self
    }

    pub fn columns_menu(mut self, show: bool) -> Self {
        self.show_columns_menu = show;
        self
    }

    pub fn actions(mut self, actions: impl IntoIterator<Item = DataAction>) -> Self {
        self.actions = Rc::new(actions.into_iter().collect());
        self
    }

    pub fn bulk_actions(mut self, actions: impl IntoIterator<Item = DataAction>) -> Self {
        self.bulk_actions = Rc::new(actions.into_iter().collect());
        self
    }

    pub fn sort(mut self, sort: Option<DataSort>) -> Self {
        self.sort = sort;
        self
    }

    pub fn page_size(mut self, page_size: usize) -> Self {
        self.page_size = page_size;
        self
    }

    pub fn page_sizes(mut self, sizes: impl IntoIterator<Item = usize>) -> Self {
        self.page_sizes = sizes.into_iter().collect();
        self
    }

    pub fn density(mut self, density: DataTableDensity) -> Self {
        self.density = density;
        self
    }

    pub fn striped(mut self, striped: bool) -> Self {
        self.striped = striped;
        self
    }

    pub fn dividers(mut self, dividers: bool) -> Self {
        self.dividers = dividers;
        self
    }

    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    pub fn empty(
        mut self,
        title: impl Into<SharedString>,
        description: impl Into<SharedString>,
    ) -> Self {
        self.empty_title = Some(title.into());
        self.empty_description = Some(description.into());
        self
    }

    pub fn labels(mut self, labels: DataTableLabels) -> Self {
        self.labels = labels;
        self
    }

    pub fn on_selection_change(mut self, f: impl Fn(&[RowId]) + 'static) -> Self {
        self.on_selection_change = Some(Rc::new(f));
        self
    }

    pub fn on_sort_change(mut self, f: impl Fn(Option<DataSort>) + 'static) -> Self {
        self.on_sort_change = Some(Rc::new(f));
        self
    }

    pub fn on_page_change(mut self, f: impl Fn(usize) + 'static) -> Self {
        self.on_page_change = Some(Rc::new(f));
        self
    }

    pub fn on_filter_change(
        mut self,
        f: impl Fn(&[(SharedString, SharedString)], &str) + 'static,
    ) -> Self {
        self.on_filter_change = Some(Rc::new(f));
        self
    }

    pub fn on_action(mut self, f: impl Fn(&str, &RowId) + 'static) -> Self {
        self.on_action = Some(Rc::new(f));
        self
    }

    pub fn on_bulk_action(mut self, f: impl Fn(&str, &[RowId]) + 'static) -> Self {
        self.on_bulk_action = Some(Rc::new(f));
        self
    }

    // ----- public state --------------------------------------------------------------------

    pub fn theme(&self) -> Theme {
        self.theme
    }

    pub fn focus_handle(&self) -> FocusHandle {
        self.focus.clone()
    }

    pub fn focus(&self, window: &mut Window) {
        window.focus(&self.focus);
    }

    pub fn row_data(&self) -> &[DataRow] {
        self.rows.as_slice()
    }

    pub fn selection(&self) -> Vec<RowId> {
        self.selection_in_row_order()
    }

    pub fn sort_value(&self) -> Option<DataSort> {
        self.sort.clone()
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn filters_value(&self) -> &[(SharedString, SharedString)] {
        &self.filters
    }

    pub fn page(&self) -> usize {
        self.page
    }

    pub fn page_count(&self) -> usize {
        let total = self.filtered_sorted().len();
        self.page_count_of(total)
    }

    /// Number of rows the search and the filters leave.
    pub fn result_count(&self) -> usize {
        self.filtered_sorted().len()
    }

    pub fn is_loading(&self) -> bool {
        self.loading
    }

    // ----- setters -------------------------------------------------------------------------

    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        if self.theme == theme {
            return;
        }
        self.theme = theme;
        self.search
            .update(cx, |field, cx| field.set_theme(theme, cx));
        for (_, field) in &self.filter_fields {
            field.update(cx, |field, cx| field.set_theme(theme, cx));
        }
        cx.notify();
    }

    pub fn set_columns(
        &mut self,
        columns: impl IntoIterator<Item = DataColumn>,
        cx: &mut Context<Self>,
    ) {
        let columns: Vec<DataColumn> = columns.into_iter().collect();
        let keys: HashSet<SharedString> = columns.iter().map(|c| c.key.clone()).collect();
        self.hidden.retain(|key| keys.contains(key));
        for column in &columns {
            if column.hidden {
                self.hidden.insert(column.key.clone());
            }
        }
        self.columns = Rc::new(columns);
        self.filter_fields.clear();
        self.filter_subs.clear();
        self.filters
            .retain(|(key, value)| keys.contains(key) && !value.is_empty());
        self.ensure_active(cx);
        cx.notify();
    }

    pub fn set_rows(&mut self, rows: impl IntoIterator<Item = DataRow>, cx: &mut Context<Self>) {
        self.rows = Rc::new(rows.into_iter().collect());
        let ids: HashSet<RowId> = self.rows.iter().map(|row| row.id().clone()).collect();
        let before = self.selection.len();
        self.selection.retain(|id| ids.contains(id));
        if self.active.as_ref().is_some_and(|id| !ids.contains(id)) {
            self.active = None;
        }
        if self.anchor.as_ref().is_some_and(|id| !ids.contains(id)) {
            self.anchor = None;
        }
        if self.menu_row.as_ref().is_some_and(|id| !ids.contains(id)) {
            self.menu_row = None;
        }
        self.ensure_active(cx);
        if before != self.selection.len() {
            self.notify_selection(cx);
        }
        cx.notify();
    }

    pub fn update_row(
        &mut self,
        id: &RowId,
        patch: impl FnOnce(&mut DataRow),
        cx: &mut Context<Self>,
    ) {
        let Some(row) = Rc::make_mut(&mut self.rows)
            .iter_mut()
            .find(|row| row.id() == id)
        else {
            return;
        };
        patch(row);
        self.ensure_active(cx);
        cx.notify();
    }

    pub fn remove_rows(&mut self, ids: &[RowId], cx: &mut Context<Self>) {
        if ids.is_empty() {
            return;
        }
        let gone: HashSet<&RowId> = ids.iter().collect();
        Rc::make_mut(&mut self.rows).retain(|row| !gone.contains(row.id()));
        let before = self.selection.len();
        self.selection.retain(|id| !gone.contains(id));
        if self.active.as_ref().is_some_and(|id| gone.contains(id)) {
            self.active = None;
        }
        if self.anchor.as_ref().is_some_and(|id| gone.contains(id)) {
            self.anchor = None;
        }
        if self.menu_row.as_ref().is_some_and(|id| gone.contains(id)) {
            self.menu_row = None;
        }
        self.ensure_active(cx);
        if before != self.selection.len() {
            self.notify_selection(cx);
        }
        cx.notify();
    }

    pub fn set_loading(&mut self, loading: bool, cx: &mut Context<Self>) {
        if self.loading == loading {
            return;
        }
        self.loading = loading;
        cx.notify();
    }

    pub fn set_query(&mut self, query: impl Into<String>, cx: &mut Context<Self>) {
        let query = query.into();
        if self.query == query {
            return;
        }
        self.query = query.clone();
        let field = self.search.clone();
        field.update(cx, |field, cx| field.set_text(&query, cx));
        self.page = 0;
        self.ensure_active(cx);
        self.emit_filter(cx);
        cx.notify();
    }

    pub fn set_filter(
        &mut self,
        key: impl Into<SharedString>,
        value: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) {
        let key = key.into();
        let value = value.into();
        self.filters.retain(|(existing, _)| existing != &key);
        if !value.is_empty() {
            self.filters.push((key.clone(), value.clone()));
        }
        if let Some((_, field)) = self.filter_fields.iter().find(|(k, _)| k == &key) {
            field.update(cx, |field, cx| field.set_text(value.as_ref(), cx));
        }
        self.page = 0;
        self.ensure_active(cx);
        self.emit_filter(cx);
        cx.notify();
    }

    pub fn clear_filters(&mut self, cx: &mut Context<Self>) {
        if self.filters.is_empty() {
            return;
        }
        self.filters.clear();
        for (_, field) in &self.filter_fields {
            field.update(cx, |field, cx| field.set_text("", cx));
        }
        self.page = 0;
        self.ensure_active(cx);
        self.emit_filter(cx);
        cx.notify();
    }

    pub fn clear_query(&mut self, cx: &mut Context<Self>) {
        self.set_query("", cx);
    }

    /// Sorts by `key` (`None` clears the order), as the web `sortBy`.
    pub fn sort_by(
        &mut self,
        key: Option<impl Into<SharedString>>,
        direction: SortDirection,
        cx: &mut Context<Self>,
    ) {
        let sort = key.map(|key| DataSort::new(key, direction));
        self.apply_sort(sort, cx);
    }

    /// Ascending, descending, then no order (`engine.ts:1070-1073`).
    pub fn cycle_sort(&mut self, key: impl Into<SharedString>, cx: &mut Context<Self>) {
        let key = key.into();
        let next = match &self.sort {
            Some(sort) if sort.key == key => match sort.direction {
                SortDirection::Asc => Some(DataSort::new(key, SortDirection::Desc)),
                SortDirection::Desc => None,
            },
            _ => Some(DataSort::new(key, SortDirection::Asc)),
        };
        self.apply_sort(next, cx);
    }

    pub fn set_page(&mut self, page: usize, cx: &mut Context<Self>) {
        let pages = self.page_count_of(self.filtered_sorted().len());
        let target = page.min(pages.saturating_sub(1));
        if target == self.page {
            return;
        }
        self.page_dir = if target > self.page { 1 } else { -1 };
        self.page_started = Some(motion::now());
        self.last_page = self.page;
        self.page = target;
        if let Some(callback) = &self.on_page_change {
            callback(self.page);
        }
        cx.emit(DataTableEvent::PageChanged(self.page));
        self.ensure_active(cx);
        cx.notify();
    }

    pub fn change_page(&mut self, delta: i32, cx: &mut Context<Self>) {
        let pages = self.page_count_of(self.filtered_sorted().len());
        if pages == 0 {
            return;
        }
        let next = if delta.is_negative() {
            self.page.saturating_sub(delta.unsigned_abs() as usize)
        } else {
            (self.page + delta as usize).min(pages - 1)
        };
        self.set_page(next, cx);
    }

    pub fn set_page_size(&mut self, size: usize, cx: &mut Context<Self>) {
        if self.page_size == size {
            return;
        }
        self.page_size = size;
        self.page = 0;
        self.page_started = None;
        self.ensure_active(cx);
        cx.notify();
    }

    pub fn select(&mut self, ids: impl IntoIterator<Item = RowId>, cx: &mut Context<Self>) {
        let next: HashSet<RowId> = ids.into_iter().collect();
        if next == self.selection {
            return;
        }
        self.selection = next;
        self.notify_selection(cx);
        cx.notify();
    }

    pub fn clear_selection(&mut self, cx: &mut Context<Self>) {
        if self.selection.is_empty() {
            return;
        }
        self.selection.clear();
        self.notify_selection(cx);
        cx.notify();
    }

    pub fn set_density(&mut self, density: DataTableDensity, cx: &mut Context<Self>) {
        if self.density != density {
            self.density = density;
            cx.notify();
        }
    }

    pub fn set_striped(&mut self, striped: bool, cx: &mut Context<Self>) {
        if self.striped != striped {
            self.striped = striped;
            cx.notify();
        }
    }

    pub fn set_dividers(&mut self, dividers: bool, cx: &mut Context<Self>) {
        if self.dividers != dividers {
            self.dividers = dividers;
            cx.notify();
        }
    }

    pub fn set_labels(&mut self, labels: DataTableLabels, cx: &mut Context<Self>) {
        self.labels = labels;
        self.sync_search_placeholder(cx);
        cx.notify();
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.ensure_active(cx);
        cx.notify();
    }

    // ----- internals -----------------------------------------------------------------------

    fn sync_search_placeholder(&mut self, cx: &mut Context<Self>) {
        let placeholder = self
            .search_placeholder
            .clone()
            .unwrap_or_else(|| self.labels.search_placeholder.clone());
        if self.search_placeholder_current != placeholder {
            let next = placeholder.clone();
            self.search
                .update(cx, |field, cx| field.set_placeholder(next, cx));
            self.search_placeholder_current = placeholder;
        }
    }

    fn set_query_text(&mut self, query: String, cx: &mut Context<Self>) {
        if self.query == query {
            return;
        }
        self.query = query;
        self.page = 0;
        self.ensure_active(cx);
        self.emit_filter(cx);
        cx.notify();
    }

    fn apply_sort(&mut self, sort: Option<DataSort>, cx: &mut Context<Self>) {
        if self.sort == sort {
            return;
        }
        self.sort = sort.clone();
        let angle = match &sort {
            Some(DataSort {
                direction: SortDirection::Desc,
                ..
            }) => 180.0,
            _ => 0.0,
        };
        self.sort_angle.to(angle, SORT_ARROW_DURATION, ease::SWATCH);
        self.ensure_active(cx);
        if let Some(callback) = &self.on_sort_change {
            callback(sort.clone());
        }
        cx.emit(DataTableEvent::SortChanged(sort));
        cx.notify();
    }

    fn visible_columns(&self) -> Vec<&DataColumn> {
        self.columns
            .iter()
            .filter(|column| !self.hidden.contains(&column.key))
            .collect()
    }

    fn column(&self, key: &str) -> Option<&DataColumn> {
        self.columns.iter().find(|column| column.key == key)
    }

    fn text_of(&self, row: &DataRow, column: &DataColumn) -> SharedString {
        text_of_column(row, column, &self.labels)
    }

    fn matches_text(&self, row: &DataRow, column: &DataColumn, needle: &str) -> bool {
        fold_text(self.text_of(row, column).as_ref()).contains(needle)
    }

    fn filtered_sorted(&self) -> Vec<usize> {
        let needle = fold_text(self.query.trim());
        let filters: Vec<(&DataColumn, String)> = self
            .filters
            .iter()
            .filter(|(_, value)| !value.trim().is_empty())
            .filter_map(|(key, value)| {
                self.column(key)
                    .map(|column| (column, fold_text(value.trim())))
            })
            .collect();
        let visible = self.visible_columns();
        let mut list: Vec<usize> = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, row)| {
                filters
                    .iter()
                    .all(|(column, value)| self.matches_text(row, column, value))
            })
            .filter(|(_, row)| {
                needle.is_empty()
                    || visible
                        .iter()
                        .any(|column| column.searchable && self.matches_text(row, column, &needle))
            })
            .map(|(ix, _)| ix)
            .collect();
        if let Some(sort) = &self.sort
            && let Some(column) = self.column(&sort.key)
        {
            let direction = sort.direction;
            list.sort_by(|&a, &b| {
                let va = self.rows[a].value(column.key.as_ref());
                let vb = self.rows[b].value(column.key.as_ref());
                compare_values(va, vb, column.kind, direction)
            });
        }
        list
    }

    fn page_count_of(&self, count: usize) -> usize {
        if self.page_size == 0 {
            1
        } else {
            count.max(1).div_ceil(self.page_size)
        }
    }

    fn page_slice(&self, results: &[usize]) -> Range<usize> {
        if self.page_size == 0 {
            0..results.len()
        } else {
            let start = (self.page * self.page_size).min(results.len());
            let end = (start + self.page_size).min(results.len());
            start..end
        }
    }

    fn ensure_active(&mut self, _cx: &mut Context<Self>) {
        let results = self.filtered_sorted();
        let range = self.page_slice(&results);
        let shown = &results[range];
        let shown_ids: HashSet<&RowId> = shown.iter().map(|&ix| self.rows[ix].id()).collect();
        if self
            .active
            .as_ref()
            .is_some_and(|id| !shown_ids.contains(id))
        {
            self.active = shown.first().map(|&ix| self.rows[ix].id().clone());
        } else if self.active.is_none() {
            self.active = shown.first().map(|&ix| self.rows[ix].id().clone());
        }
    }

    fn active_index(&self) -> Option<usize> {
        let results = self.filtered_sorted();
        let range = self.page_slice(&results);
        let shown = &results[range];
        let active = self.active.as_ref()?;
        shown.iter().position(|&ix| self.rows[ix].id() == active)
    }

    fn move_active(&mut self, delta: i32, window: &mut Window, cx: &mut Context<Self>) {
        let results = self.filtered_sorted();
        let range = self.page_slice(&results);
        let shown = &results[range];
        if shown.is_empty() {
            return;
        }
        let current = self.active_index().unwrap_or(0);
        let next = if delta.is_negative() {
            current.saturating_sub(delta.unsigned_abs() as usize)
        } else {
            (current + delta as usize).min(shown.len() - 1)
        };
        self.active = Some(self.rows[shown[next]].id().clone());
        if self.virtualized(shown.len()) {
            self.scroll.scroll_to_item(next, gpui::ScrollStrategy::Top);
        }
        cx.notify();
        let _ = window;
    }

    fn set_active_to(&mut self, edge: bool, cx: &mut Context<Self>) {
        let results = self.filtered_sorted();
        let range = self.page_slice(&results);
        let shown = &results[range];
        let target = if edge { shown.last() } else { shown.first() };
        if let Some(&ix) = target {
            self.active = Some(self.rows[ix].id().clone());
            if self.virtualized(shown.len()) {
                let item = if edge { shown.len() - 1 } else { 0 };
                self.scroll.scroll_to_item(item, gpui::ScrollStrategy::Top);
            }
            cx.notify();
        }
    }

    fn handle_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let shift = event.keystroke.modifiers.shift;
        match key {
            "down" => self.move_active(1, window, cx),
            "up" => self.move_active(-1, window, cx),
            "home" => self.set_active_to(false, cx),
            "end" => self.set_active_to(true, cx),
            "space" => {
                if let Some(id) = self.active.clone() {
                    self.toggle_row(&id, shift, cx);
                }
            }
            "pageup" => self.change_page(-1, cx),
            "pagedown" => self.change_page(1, cx),
            "escape" => self.clear_selection(cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn toggle_row(&mut self, id: &RowId, shift: bool, cx: &mut Context<Self>) {
        if !self.selectable {
            return;
        }
        let results = self.filtered_sorted();
        let range = self.page_slice(&results);
        let shown: Vec<RowId> = results[range]
            .iter()
            .map(|&ix| self.rows[ix].id().clone())
            .collect();
        if shift
            && let Some(anchor) = self.anchor.clone()
            && let (Some(a), Some(b)) = (
                shown.iter().position(|each| each == &anchor),
                shown.iter().position(|each| each == id),
            )
        {
            let (start, end) = if a <= b { (a, b) } else { (b, a) };
            let select = !self.selection.contains(id);
            for row_id in &shown[start..=end] {
                if select {
                    self.selection.insert(row_id.clone());
                } else {
                    self.selection.remove(row_id);
                }
            }
            self.anchor = Some(id.clone());
        } else {
            if self.selection.contains(id) {
                self.selection.remove(id);
            } else {
                self.selection.insert(id.clone());
            }
            self.anchor = Some(id.clone());
        }
        self.notify_selection(cx);
        cx.notify();
    }

    fn toggle_page_selection(&mut self, cx: &mut Context<Self>) {
        if !self.selectable {
            return;
        }
        let results = self.filtered_sorted();
        let range = self.page_slice(&results);
        let page: Vec<RowId> = results[range]
            .iter()
            .map(|&ix| self.rows[ix].id().clone())
            .collect();
        let all = !page.is_empty() && page.iter().all(|id| self.selection.contains(id));
        for id in page {
            if all {
                self.selection.remove(&id);
            } else {
                self.selection.insert(id);
            }
        }
        self.notify_selection(cx);
        cx.notify();
    }

    fn select_page_and_more(&mut self, cx: &mut Context<Self>) {
        for &ix in &self.filtered_sorted() {
            self.selection.insert(self.rows[ix].id().clone());
        }
        self.notify_selection(cx);
        cx.notify();
    }

    fn activate_row(&mut self, id: &RowId, cx: &mut Context<Self>) {
        if self.active.as_ref() != Some(id) {
            self.active = Some(id.clone());
            cx.notify();
        }
    }

    fn open_row_menu(&mut self, id: &RowId, cx: &mut Context<Self>) {
        self.menu_row = if self.menu_row.as_ref() == Some(id) {
            None
        } else {
            Some(id.clone())
        };
        cx.notify();
    }

    fn toggle_column(&mut self, key: &SharedString, cx: &mut Context<Self>) {
        if self.hidden.contains(key) {
            self.hidden.remove(key);
        } else {
            if self.visible_columns().len() <= 1 {
                return;
            }
            self.hidden.insert(key.clone());
        }
        self.ensure_active(cx);
        cx.notify();
    }

    fn run_action(&mut self, row: &RowId, action: &SharedString, cx: &mut Context<Self>) {
        self.menu_row = None;
        if let Some(callback) = &self.on_action {
            callback(action.as_ref(), row);
        }
        cx.emit(DataTableEvent::Action {
            action: action.clone(),
            row: row.clone(),
        });
        cx.notify();
    }

    fn run_bulk_action(&mut self, action: &SharedString, cx: &mut Context<Self>) {
        let rows = self.selection_in_row_order();
        if let Some(callback) = &self.on_bulk_action {
            callback(action.as_ref(), &rows);
        }
        cx.emit(DataTableEvent::BulkAction {
            action: action.clone(),
            rows,
        });
        cx.notify();
    }

    fn selection_in_row_order(&self) -> Vec<RowId> {
        self.rows
            .iter()
            .map(|row| row.id())
            .filter(|id| self.selection.contains(*id))
            .cloned()
            .collect()
    }

    fn notify_selection(&mut self, cx: &mut Context<Self>) {
        let ids = self.selection_in_row_order();
        self.bulk_count.set(ids.len().to_string());
        if let Some(callback) = &self.on_selection_change {
            callback(&ids);
        }
        cx.emit(DataTableEvent::SelectionChanged(ids));
        if self.selection.is_empty() {
            self.bulk
                .to(0.0, BULK_EXIT_DURATION, crate::motion::gsap::POWER2_IN);
        } else {
            self.bulk.to(1.0, BULK_ENTER_DURATION, ease::POP);
        }
        cx.notify();
    }

    fn emit_filter(&mut self, cx: &mut Context<Self>) {
        if let Some(callback) = &self.on_filter_change {
            callback(&self.filters, &self.query);
        }
        cx.emit(DataTableEvent::FilterChanged {
            query: self.query.clone(),
            filters: self.filters.clone(),
        });
    }

    fn open_filters(&mut self, cx: &mut Context<Self>) {
        self.ensure_filter_fields(cx);
        self.filters_open = true;
        self.filters_opened_at = Some(motion::now());
        cx.notify();
    }

    fn ensure_filter_fields(&mut self, cx: &mut Context<Self>) {
        let keys: Vec<SharedString> = self
            .columns
            .iter()
            .filter(|column| column.filterable)
            .map(|column| column.key.clone())
            .collect();
        if self
            .filter_fields
            .iter()
            .map(|(key, _)| key.clone())
            .eq(keys.iter().cloned())
        {
            return;
        }
        self.filter_fields.clear();
        self.filter_subs.clear();
        let theme = self.theme;
        let placeholder = self.labels.filter_contains.clone();
        for key in keys {
            let value = self
                .filters
                .iter()
                .find(|(existing, _)| existing == &key)
                .map(|(_, value)| value.clone())
                .unwrap_or_default();
            let field = cx.new(|cx| {
                TextField::new(theme, cx)
                    .placeholder(placeholder.clone())
                    .with_text(value.as_ref())
            });
            let entity = field.clone();
            let sub = cx.subscribe(&field, move |this, field, event: &TextFieldEvent, cx| {
                if !matches!(event, TextFieldEvent::Changed) {
                    return;
                }
                let text = field.read(cx).text().to_string();
                this.on_filter_field_changed(&entity, text, cx);
            });
            self.filter_subs.push(sub);
            self.filter_fields.push((key, field));
        }
    }

    fn on_filter_field_changed(
        &mut self,
        field: &Entity<TextField>,
        text: String,
        cx: &mut Context<Self>,
    ) {
        let Some(key) = self
            .filter_fields
            .iter()
            .find(|(_, entity)| entity == field)
            .map(|(key, _)| key.clone())
        else {
            return;
        };
        self.filters.retain(|(existing, _)| existing != &key);
        if !text.trim().is_empty() {
            self.filters.push((key, SharedString::from(text)));
        }
        self.page = 0;
        self.ensure_active(cx);
        self.emit_filter(cx);
        cx.notify();
    }

    fn virtualized(&self, shown_len: usize) -> bool {
        shown_len > VIRTUALIZE_ABOVE
    }

    fn min_width(&self) -> f32 {
        let fixed: f32 = self
            .visible_columns()
            .iter()
            .filter_map(|column| column.width)
            .sum();
        let flexible = self
            .visible_columns()
            .iter()
            .filter(|column| column.width.is_none())
            .count();
        let selector = if self.selectable { 34.0 } else { 0.0 };
        let actions = if self.has_row_actions() { 44.0 } else { 0.0 };
        3.0 + selector + fixed + flexible as f32 * 140.0 + actions
    }

    fn has_row_actions(&self) -> bool {
        !self.actions.is_empty()
    }

    fn bulk_visible(&self) -> bool {
        !self.selection.is_empty()
    }
}

pub(super) fn text_of_column(
    row: &DataRow,
    column: &DataColumn,
    labels: &DataTableLabels,
) -> SharedString {
    let value = row.value(column.key.as_ref());
    if let Some(format) = &column.format {
        return format(value, row);
    }
    if value.is_empty() {
        return SharedString::default();
    }
    match column.kind {
        DataColumnType::Number => match value {
            DataValue::Number(number) => SharedString::from(format_number(*number)),
            other => other.text(),
        },
        DataColumnType::Date => match value {
            DataValue::Date(date) => SharedString::from(format_date(*date)),
            other => other.text(),
        },
        DataColumnType::Boolean => match value {
            DataValue::Bool(value) => {
                if *value {
                    labels.yes.clone()
                } else {
                    labels.no.clone()
                }
            }
            DataValue::Empty => SharedString::default(),
            other => other.text(),
        },
        DataColumnType::Select => {
            let text = value.text();
            column
                .options
                .iter()
                .find(|option| option.value == text)
                .map(|option| option.label.clone())
                .unwrap_or(text)
        }
        DataColumnType::Text => value.text(),
    }
}

fn compare_values(
    a: &DataValue,
    b: &DataValue,
    kind: DataColumnType,
    direction: SortDirection,
) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let (empty_a, empty_b) = (a.is_empty(), b.is_empty());
    let base = match (empty_a, empty_b) {
        (true, true) => Ordering::Equal,
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        (false, false) => match kind {
            DataColumnType::Number => match (a, b) {
                (DataValue::Number(x), DataValue::Number(y)) => {
                    x.partial_cmp(y).unwrap_or(Ordering::Equal)
                }
                _ => fold_text(a.text().as_ref()).cmp(&fold_text(b.text().as_ref())),
            },
            DataColumnType::Date => match (a, b) {
                (DataValue::Date(x), DataValue::Date(y)) => x.cmp(y),
                _ => fold_text(a.text().as_ref()).cmp(&fold_text(b.text().as_ref())),
            },
            DataColumnType::Boolean => match (a, b) {
                (DataValue::Bool(x), DataValue::Bool(y)) => x.cmp(y),
                _ => fold_text(a.text().as_ref()).cmp(&fold_text(b.text().as_ref())),
            },
            _ => fold_text(a.text().as_ref()).cmp(&fold_text(b.text().as_ref())),
        },
    };
    if empty_a || empty_b {
        base
    } else if direction == SortDirection::Desc {
        base.reverse()
    } else {
        base
    }
}

fn format_number(value: f64) -> String {
    if !value.is_finite() {
        return "-".to_string();
    }
    let decimals = if (value.fract()).abs() < f64::EPSILON {
        0
    } else {
        2
    };
    crate::motion::NumberFormat::ES
        .decimals(decimals)
        .format(value)
}

fn format_date(date: Date) -> String {
    let month = month_name_short(date.month(), "es").unwrap_or("");
    format!("{} {} {}", date.day(), month, date.year())
}

/// Accent- and case-insensitive text (`core/mark.ts`).
pub(crate) fn fold_text(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|ch| match ch {
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            _ => ch,
        })
        .collect()
}

fn highlight_ranges(text: &str, query: &str) -> Vec<Range<usize>> {
    let needle = fold_text(query.trim());
    if needle.is_empty() {
        return Vec::new();
    }
    let mut folded = String::new();
    let mut start_ix = Vec::new();
    for (byte_ix, ch) in text.char_indices() {
        let mut buffer = [0u8; 4];
        let folded_char = fold_text(ch.encode_utf8(&mut buffer));
        start_ix.push((folded.len(), byte_ix));
        folded.push_str(&folded_char);
    }
    let mut ranges = Vec::new();
    let mut from = 0;
    while let Some(found) = folded[from..].find(&needle) {
        let folded_start = from + found;
        let folded_end = folded_start + needle.len();
        let byte_start = start_ix
            .iter()
            .find(|(folded_ix, _)| *folded_ix == folded_start)
            .map(|(_, byte_ix)| *byte_ix);
        let byte_end = start_ix
            .iter()
            .find(|(folded_ix, _)| *folded_ix >= folded_end)
            .map(|(_, byte_ix)| *byte_ix)
            .unwrap_or(text.len());
        if let Some(byte_start) = byte_start {
            ranges.push(byte_start..byte_end);
        }
        from = folded_end;
        if from >= folded.len() {
            break;
        }
    }
    ranges
}
