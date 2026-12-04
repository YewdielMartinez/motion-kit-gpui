//! `JsonViewer`: zero-dependency JSON parser and interactive tree inspector rendered in
//! `Geist Mono` (`theme.typography.mono_family`) with semantic type coloring, search filtering,
//! and clipboard copy via [`CopyButton`].
//!
//! ```ignore
//! JsonViewer::from_str("payload", &theme, r#"{"ok": true, "count": 42}"#)
//!     .expanded(expanded)
//!     .selected(selected)
//!     .copyable(true)
//!     .h(px(260.0))
//! ```
//!
//! Motion follows the web json-viewer (built on the tree-view engine): `30 px` rows
//! (`json-viewer.css:114`), the chevron turns in `300 ms` `SWATCH`, the rows of a branch that opens
//! slide in from `-6 px` (`RowEnter::BRANCH_OPEN`), keys that appear in new data slide in from
//! `-8 px` (`RowEnter::WELCOME`) and opening several branches at once ("expand all") brings the
//! first 40 rows in `12 ms` apart (`RowEnter::EXPAND_ALL`, `json-viewer/engine.ts:389`).

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    App, ClipboardItem, Context, Div, ElementId, FontWeight, HighlightStyle, IntoElement,
    KeyDownEvent, ParentElement, RenderOnce, Rgba, SharedString, StyleRefinement, Styled,
    StyledText, Transformation, Window, div, prelude::*, px, radians,
};
use mk_icons::{Icon, icon};
use mk_theme::{Radius, Theme};

use crate::button::ButtonSize;
use crate::color_math::parse_color;
use crate::copy_button::{COPY_REVERT_DURATION, CopyButton};
use crate::empty_state::EmptyState;
use crate::focus;
use crate::layout_probe::{self, BoxKind};
use crate::motion::{self, RowEnter};
use crate::tree_view::{
    TREE_CHEVRON_DURATION, TREE_HOVER_ALPHA, TreeNode, fold_text, highlight_match_ranges,
    tree_chevron_radians_at,
};

const FLASH_DURATION: Duration = motion::duration::BASE;
/// Row height: `1.875rem` (`json-viewer.css:114`).
const ROW_HEIGHT: f32 = 30.0;

/// What opened last, for the row entrance.
#[derive(Clone, Debug, PartialEq)]
enum Opened {
    /// One branch: its rows slide in (`RowEnter::BRANCH_OPEN`).
    Branch(SharedString),
    /// Several branches at once ("expand all"): every row (`RowEnter::EXPAND_ALL`).
    All,
}

type ToggleFn = Rc<dyn Fn(SharedString, bool, &mut Window, &mut App) + 'static>;
type SelectFn = Rc<dyn Fn(SharedString, &mut Window, &mut App) + 'static>;

/// Zero-dependency JSON value model.
#[derive(Clone, Debug, PartialEq)]
pub enum JsonValue {
    Null,
    Bool(bool),
    Number(f64),
    String(SharedString),
    Array(Vec<JsonValue>),
    Object(Vec<(SharedString, JsonValue)>),
}

impl JsonValue {
    /// Formats the value as indented JSON text.
    pub fn to_pretty_string(&self) -> String {
        let mut out = String::new();
        self.write_pretty(&mut out, 0);
        out
    }

    fn write_pretty(&self, out: &mut String, indent: usize) {
        match self {
            JsonValue::Null => out.push_str("null"),
            JsonValue::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            JsonValue::Number(n) => {
                if n.fract() == 0.0 && n.abs() < 1e15 {
                    out.push_str(&format!("{n:.0}"));
                } else {
                    out.push_str(&n.to_string());
                }
            }
            JsonValue::String(s) => {
                out.push('"');
                for ch in s.chars() {
                    match ch {
                        '"' => out.push_str("\\\""),
                        '\\' => out.push_str("\\\\"),
                        '\n' => out.push_str("\\n"),
                        '\r' => out.push_str("\\r"),
                        '\t' => out.push_str("\\t"),
                        c => out.push(c),
                    }
                }
                out.push('"');
            }
            JsonValue::Array(items) => {
                if items.is_empty() {
                    out.push_str("[]");
                    return;
                }
                out.push_str("[\n");
                for (i, item) in items.iter().enumerate() {
                    out.push_str(&"  ".repeat(indent + 1));
                    item.write_pretty(out, indent + 1);
                    if i + 1 < items.len() {
                        out.push(',');
                    }
                    out.push('\n');
                }
                out.push_str(&"  ".repeat(indent));
                out.push(']');
            }
            JsonValue::Object(entries) => {
                if entries.is_empty() {
                    out.push_str("{}");
                    return;
                }
                out.push_str("{\n");
                for (i, (k, v)) in entries.iter().enumerate() {
                    out.push_str(&"  ".repeat(indent + 1));
                    JsonValue::String(k.clone()).write_pretty(out, indent + 1);
                    out.push_str(": ");
                    v.write_pretty(out, indent + 1);
                    if i + 1 < entries.len() {
                        out.push(',');
                    }
                    out.push('\n');
                }
                out.push_str(&"  ".repeat(indent));
                out.push('}');
            }
        }
    }
}

/// Error returned by [`parse_json`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JsonParseError {
    pub message: String,
    pub offset: usize,
}

struct Parser<'a> {
    src: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            src: input.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while let Some(&b) = self.src.get(self.pos) {
            if matches!(b, b' ' | b'\t' | b'\n' | b'\r') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn err(&self, msg: &str) -> JsonParseError {
        JsonParseError {
            message: msg.to_string(),
            offset: self.pos,
        }
    }

    fn peek(&self) -> Option<u8> {
        self.src.get(self.pos).copied()
    }

    fn parse_value(&mut self) -> Result<JsonValue, JsonParseError> {
        self.skip_ws();
        match self.peek() {
            Some(b'n') => self.parse_literal(b"null", JsonValue::Null),
            Some(b't') => self.parse_literal(b"true", JsonValue::Bool(true)),
            Some(b'f') => self.parse_literal(b"false", JsonValue::Bool(false)),
            Some(b'"') => self.parse_string().map(JsonValue::String),
            Some(b'[') => self.parse_array(),
            Some(b'{') => self.parse_object(),
            Some(b'-' | b'0'..=b'9') => self.parse_number(),
            Some(_) => Err(self.err("carácter inesperado")),
            None => Err(self.err("fin de entrada inesperado")),
        }
    }

    fn parse_literal(&mut self, lit: &[u8], val: JsonValue) -> Result<JsonValue, JsonParseError> {
        if self.src[self.pos..].starts_with(lit) {
            self.pos += lit.len();
            Ok(val)
        } else {
            Err(self.err("literal inválido"))
        }
    }

    fn parse_string(&mut self) -> Result<SharedString, JsonParseError> {
        if self.peek() != Some(b'"') {
            return Err(self.err("se esperaba '\"'"));
        }
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.src.len() {
            let b = self.src[self.pos];
            if b == b'"' {
                self.pos += 1;
                return Ok(SharedString::from(out));
            }
            if b == b'\\' {
                self.pos += 1;
                let esc = self.peek().ok_or_else(|| self.err("escape incompleto"))?;
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000C}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let hex_slice = self
                            .src
                            .get(self.pos..self.pos + 4)
                            .ok_or_else(|| self.err("escape \\u incompleto"))?;
                        let hex_str = std::str::from_utf8(hex_slice)
                            .map_err(|_| self.err("escape \\u no UTF-8"))?;
                        let code = u32::from_str_radix(hex_str, 16)
                            .map_err(|_| self.err("código \\u inválido"))?;
                        let ch = char::from_u32(code).unwrap_or('\u{FFFD}');
                        out.push(ch);
                        self.pos += 4;
                    }
                    _ => return Err(self.err("secuencia de escape inválida")),
                }
            } else {
                let tail = std::str::from_utf8(&self.src[self.pos..])
                    .map_err(|_| self.err("UTF-8 inválido"))?;
                let Some(ch) = tail.chars().next() else {
                    break;
                };
                out.push(ch);
                self.pos += ch.len_utf8();
            }
        }
        Err(self.err("cadena sin cerrar"))
    }

    fn parse_number(&mut self) -> Result<JsonValue, JsonParseError> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.pos += 1;
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        let slice = std::str::from_utf8(&self.src[start..self.pos])
            .map_err(|_| self.err("número inválido"))?;
        let n: f64 = slice.parse().map_err(|_| self.err("número inválido"))?;
        Ok(JsonValue::Number(n))
    }

    fn parse_array(&mut self) -> Result<JsonValue, JsonParseError> {
        self.pos += 1;
        self.skip_ws();
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonValue::Array(items));
        }
        loop {
            items.push(self.parse_value()?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b']') => {
                    self.pos += 1;
                    return Ok(JsonValue::Array(items));
                }
                _ => return Err(self.err("se esperaba ',' o ']'")),
            }
        }
    }

    fn parse_object(&mut self) -> Result<JsonValue, JsonParseError> {
        self.pos += 1;
        self.skip_ws();
        let mut entries = Vec::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonValue::Object(entries));
        }
        loop {
            self.skip_ws();
            let key = self.parse_string()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err(self.err("se esperaba ':'"));
            }
            self.pos += 1;
            let val = self.parse_value()?;
            entries.push((key, val));
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(JsonValue::Object(entries));
                }
                _ => return Err(self.err("se esperaba ',' o '}'")),
            }
        }
    }
}

/// Parses a JSON string into [`JsonValue`].
///
/// ```
/// use mk_ui::json_viewer::{JsonValue, parse_json};
///
/// let v = parse_json(r#"{"name": "motion-kit", "version": 7, "ok": true}"#).unwrap();
/// assert!(matches!(v, JsonValue::Object(_)));
/// ```
pub fn parse_json(input: &str) -> Result<JsonValue, JsonParseError> {
    let mut p = Parser::new(input);
    let value = p.parse_value()?;
    p.skip_ws();
    if p.pos < p.src.len() {
        return Err(p.err("contenido sobrante tras el JSON"));
    }
    Ok(value)
}

fn value_summary(v: &JsonValue) -> SharedString {
    match v {
        JsonValue::Null => SharedString::new_static("null"),
        JsonValue::Bool(b) => SharedString::new_static(if *b { "true" } else { "false" }),
        JsonValue::Number(n) => {
            if n.fract() == 0.0 && n.abs() < 1e15 {
                SharedString::from(format!("{n:.0}"))
            } else {
                SharedString::from(n.to_string())
            }
        }
        JsonValue::String(s) => SharedString::from(format!("\"{s}\"")),
        JsonValue::Array(items) => SharedString::from(format!("[{} elementos]", items.len())),
        JsonValue::Object(entries) => SharedString::from(format!("{{{} claves}}", entries.len())),
    }
}

fn build_tree_node(path: String, key: &str, value: &JsonValue) -> TreeNode {
    let mut node = TreeNode::new(
        SharedString::from(path.clone()),
        SharedString::from(key.to_string()),
    )
    .meta(value_summary(value));
    match value {
        JsonValue::Array(items) => {
            node = node.children(
                items
                    .iter()
                    .enumerate()
                    .map(|(i, item)| {
                        build_tree_node(format!("{path}[{i}]"), &format!("[{i}]"), item)
                    })
                    .collect(),
            );
        }
        JsonValue::Object(entries) => {
            node = node.children(
                entries
                    .iter()
                    .map(|(k, v)| build_tree_node(format!("{path}.{k}"), k.as_ref(), v))
                    .collect(),
            );
        }
        _ => {}
    }
    node
}

/// Converts a [`JsonValue`] into a [`TreeNode`] hierarchy with JSON paths (`$.user.roles[0]`).
///
/// ```
/// use mk_ui::json_viewer::{json_to_tree, parse_json};
///
/// let val = parse_json(r#"{"user": {"name": "Ada"}}"#).unwrap();
/// let nodes = json_to_tree(&val, "$");
/// assert_eq!(nodes[0].id.as_ref(), "$");
/// assert_eq!(nodes[0].children[0].id.as_ref(), "$.user");
/// ```
pub fn json_to_tree(value: &JsonValue, root_name: &str) -> Vec<TreeNode> {
    vec![build_tree_node(root_name.to_string(), root_name, value)]
}

#[derive(Clone, Copy)]
enum ValKind {
    Null,
    Bool,
    Number,
    String,
    Container,
}

struct JsonRow {
    path: SharedString,
    key: SharedString,
    summary: SharedString,
    copy_text: SharedString,
    color_swatch: Option<Rgba>,
    kind: ValKind,
    depth: usize,
    has_children: bool,
    expanded: bool,
}

fn copy_text_of(val: &JsonValue) -> SharedString {
    match val {
        JsonValue::String(s) => s.clone(),
        _ => SharedString::from(val.to_pretty_string()),
    }
}

fn json_matches(key: &str, val: &JsonValue, q_folded: &str) -> bool {
    if q_folded.is_empty() {
        return true;
    }
    if fold_text(key).contains(q_folded)
        || fold_text(value_summary(val).as_ref()).contains(q_folded)
    {
        return true;
    }
    match val {
        JsonValue::Array(items) => items
            .iter()
            .enumerate()
            .any(|(i, v)| json_matches(&format!("[{i}]"), v, q_folded)),
        JsonValue::Object(entries) => entries
            .iter()
            .any(|(k, v)| json_matches(k.as_ref(), v, q_folded)),
        _ => false,
    }
}

fn flatten_json(
    path: String,
    key: SharedString,
    val: &JsonValue,
    depth: usize,
    expanded: &HashSet<SharedString>,
    q_folded: &str,
    out: &mut Vec<JsonRow>,
) {
    if !json_matches(key.as_ref(), val, q_folded) {
        return;
    }
    let path_ss = SharedString::from(path.clone());
    let (kind, has_children) = match val {
        JsonValue::Null => (ValKind::Null, false),
        JsonValue::Bool(_) => (ValKind::Bool, false),
        JsonValue::Number(_) => (ValKind::Number, false),
        JsonValue::String(_) => (ValKind::String, false),
        JsonValue::Array(a) => (ValKind::Container, !a.is_empty()),
        JsonValue::Object(o) => (ValKind::Container, !o.is_empty()),
    };
    let color_swatch = match val {
        JsonValue::String(s) => {
            let trimmed = s.trim();
            let lower = trimmed.to_ascii_lowercase();
            if trimmed.starts_with('#')
                || lower.starts_with("rgb(")
                || lower.starts_with("rgba(")
                || lower.starts_with("hsl(")
                || lower.starts_with("hsla(")
            {
                parse_color(trimmed)
            } else {
                None
            }
        }
        _ => None,
    };
    let is_expanded = has_children && (!q_folded.is_empty() || expanded.contains(&path_ss));
    out.push(JsonRow {
        path: path_ss,
        key,
        summary: value_summary(val),
        copy_text: copy_text_of(val),
        color_swatch,
        kind,
        depth,
        has_children,
        expanded: is_expanded,
    });
    if is_expanded {
        match val {
            JsonValue::Array(items) => {
                for (i, item) in items.iter().enumerate() {
                    flatten_json(
                        format!("{path}[{i}]"),
                        SharedString::from(format!("[{i}]")),
                        item,
                        depth + 1,
                        expanded,
                        q_folded,
                        out,
                    );
                }
            }
            JsonValue::Object(entries) => {
                for (k, v) in entries {
                    flatten_json(
                        format!("{path}.{k}"),
                        k.clone(),
                        v,
                        depth + 1,
                        expanded,
                        q_folded,
                        out,
                    );
                }
            }
            _ => {}
        }
    }
}

fn collect_snapshot(
    path: String,
    val: &JsonValue,
    leaves: &mut HashMap<SharedString, SharedString>,
    keys: &mut HashSet<SharedString>,
) {
    let path_ss = SharedString::from(path.clone());
    keys.insert(path_ss.clone());
    match val {
        JsonValue::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                collect_snapshot(format!("{path}[{i}]"), item, leaves, keys);
            }
        }
        JsonValue::Object(entries) => {
            for (k, v) in entries {
                collect_snapshot(format!("{path}.{k}"), v, leaves, keys);
            }
        }
        _ => {
            leaves.insert(path_ss, value_summary(val));
        }
    }
}

#[derive(Default)]
struct JsonViewerState {
    copied_at: Option<Instant>,
    copy_gen: u64,
    row_copied: Option<(SharedString, Instant)>,
    row_copy_gen: u64,
    path_copied_at: Option<Instant>,
    path_copy_gen: u64,
    toggled_at: Option<Instant>,
    toggled_path: Option<SharedString>,
    prev_leaves: Option<HashMap<SharedString, SharedString>>,
    prev_keys: HashSet<SharedString>,
    flashes: HashMap<SharedString, Instant>,
    added: HashMap<SharedString, Instant>,
    prev_expanded: Option<HashSet<SharedString>>,
    opened: Option<(Instant, Opened)>,
}

impl JsonViewerState {
    fn trigger_copy(&mut self, cx: &mut Context<Self>) {
        self.copy_gen += 1;
        let gen_now = self.copy_gen;
        self.copied_at = Some(motion::now());
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(COPY_REVERT_DURATION).await;
            let _ = this.update(cx, |st, cx| {
                if st.copy_gen == gen_now {
                    st.copied_at = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn trigger_row_copy(&mut self, path: SharedString, cx: &mut Context<Self>) {
        self.row_copy_gen += 1;
        let gen_now = self.row_copy_gen;
        self.row_copied = Some((path, motion::now()));
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(COPY_REVERT_DURATION).await;
            let _ = this.update(cx, |st, cx| {
                if st.row_copy_gen == gen_now {
                    st.row_copied = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn trigger_path_copy(&mut self, cx: &mut Context<Self>) {
        self.path_copy_gen += 1;
        let gen_now = self.path_copy_gen;
        self.path_copied_at = Some(motion::now());
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(COPY_REVERT_DURATION).await;
            let _ = this.update(cx, |st, cx| {
                if st.path_copy_gen == gen_now {
                    st.path_copied_at = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }
}

/// Interactive JSON inspector with semantic type colors in `Geist Mono`, search filter, and copy.
#[derive(IntoElement)]
pub struct JsonViewer {
    base: Div,
    id: ElementId,
    theme: Theme,
    parsed: Result<JsonValue, JsonParseError>,
    root_name: SharedString,
    expanded: HashSet<SharedString>,
    selected: Option<SharedString>,
    query: SharedString,
    copyable: bool,
    focusable: bool,
    on_toggle: Option<ToggleFn>,
    on_select: Option<SelectFn>,
}

impl JsonViewer {
    pub fn new(id: impl Into<ElementId>, theme: &Theme, value: JsonValue) -> Self {
        let mut expanded = HashSet::new();
        expanded.insert(SharedString::new_static("$"));
        Self {
            base: div().flex().flex_col().min_h_0(),
            id: id.into(),
            theme: *theme,
            parsed: Ok(value),
            root_name: SharedString::new_static("$"),
            expanded,
            selected: None,
            query: SharedString::default(),
            copyable: true,
            focusable: true,
            on_toggle: None,
            on_select: None,
        }
    }

    pub fn parse(id: impl Into<ElementId>, theme: &Theme, input: &str) -> Self {
        let mut expanded = HashSet::new();
        expanded.insert(SharedString::new_static("$"));
        Self {
            base: div().flex().flex_col().min_h_0(),
            id: id.into(),
            theme: *theme,
            parsed: parse_json(input),
            root_name: SharedString::new_static("$"),
            expanded,
            selected: None,
            query: SharedString::default(),
            copyable: true,
            focusable: true,
            on_toggle: None,
            on_select: None,
        }
    }

    pub fn expanded(mut self, expanded: HashSet<SharedString>) -> Self {
        self.expanded = expanded;
        self
    }

    pub fn selected(mut self, selected: Option<SharedString>) -> Self {
        self.selected = selected;
        self
    }

    pub fn query(mut self, query: impl Into<SharedString>) -> Self {
        self.query = query.into();
        self
    }

    pub fn copyable(mut self, copyable: bool) -> Self {
        self.copyable = copyable;
        self
    }

    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    pub fn on_toggle(
        mut self,
        f: impl Fn(SharedString, bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_toggle = Some(Rc::new(f));
        self
    }

    pub fn on_select(mut self, f: impl Fn(SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }
}

impl Styled for JsonViewer {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl RenderOnce for JsonViewer {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        crate::ensure_init(cx);
        let t = self.theme;
        let c = t.colors;
        let ty = t.typography;
        let at = motion::now();
        let reduced = motion::reduced_motion();

        let state_entity = window.use_keyed_state(
            ElementId::NamedChild(Box::new(self.id.clone()), SharedString::new_static("state")),
            cx,
            |_, _| JsonViewerState::default(),
        );

        let mut cur_leaves = HashMap::new();
        let mut cur_keys = HashSet::new();
        if let Ok(val) = &self.parsed {
            collect_snapshot(
                self.root_name.to_string(),
                val,
                &mut cur_leaves,
                &mut cur_keys,
            );
        }

        let (
            copied_at,
            active_row_copied,
            path_copied_at,
            toggled_at,
            toggled_path,
            flashes,
            added,
            opened,
        ) = state_entity.update(cx, |st, _| {
            // Branches opened since the last render: one is a branch opening, several "expand all".
            let newly: Vec<SharedString> = match &st.prev_expanded {
                Some(prev) => self
                    .expanded
                    .iter()
                    .filter(|p| !prev.contains(*p))
                    .cloned()
                    .collect(),
                None => Vec::new(),
            };
            st.prev_expanded = Some(self.expanded.clone());
            match newly.as_slice() {
                [] => {}
                [one] => {
                    let start = match (&st.toggled_path, st.toggled_at) {
                        (Some(p), Some(t0)) if p == one => t0,
                        _ => at,
                    };
                    st.opened = Some((start, Opened::Branch(one.clone())));
                }
                _ => st.opened = Some((at, Opened::All)),
            }
            if reduced {
                st.flashes.clear();
                st.added.clear();
                st.toggled_at = None;
                st.toggled_path = None;
                st.opened = None;
            } else {
                st.flashes
                    .retain(|_, started| at.saturating_duration_since(*started) < FLASH_DURATION);
                let welcome = RowEnter::WELCOME.total(st.added.len());
                st.added
                    .retain(|_, started| at.saturating_duration_since(*started) < welcome);
                if st
                    .toggled_at
                    .is_some_and(|s| at.saturating_duration_since(s) >= TREE_CHEVRON_DURATION)
                {
                    st.toggled_at = None;
                    st.toggled_path = None;
                }
                let longest = RowEnter::EXPAND_ALL
                    .total(RowEnter::EXPAND_ALL.max_rows)
                    .max(RowEnter::BRANCH_OPEN.total(RowEnter::BRANCH_OPEN.max_rows));
                if st
                    .opened
                    .as_ref()
                    .is_some_and(|(t0, _)| at.saturating_duration_since(*t0) >= longest)
                {
                    st.opened = None;
                }
            }

            if self.parsed.is_ok() {
                if let Some(prev_leaves) = &st.prev_leaves
                    && !reduced
                {
                    for (path, summary) in &cur_leaves {
                        if prev_leaves.get(path).is_some_and(|old| old != summary) {
                            st.flashes.insert(path.clone(), at);
                        }
                    }
                    for path in &cur_keys {
                        if !st.prev_keys.contains(path) {
                            st.added.insert(path.clone(), at);
                        }
                    }
                }
                st.prev_leaves = Some(cur_leaves);
                st.prev_keys = cur_keys;
            }

            if st
                .row_copied
                .as_ref()
                .is_some_and(|(_, t0)| at.saturating_duration_since(*t0) >= COPY_REVERT_DURATION)
            {
                st.row_copied = None;
            }
            if st
                .copied_at
                .is_some_and(|t0| at.saturating_duration_since(t0) >= COPY_REVERT_DURATION)
            {
                st.copied_at = None;
            }
            if st
                .path_copied_at
                .is_some_and(|t0| at.saturating_duration_since(t0) >= COPY_REVERT_DURATION)
            {
                st.path_copied_at = None;
            }

            (
                st.copied_at,
                st.row_copied.clone(),
                st.path_copied_at,
                st.toggled_at,
                st.toggled_path.clone(),
                st.flashes.clone(),
                st.added.clone(),
                st.opened.clone(),
            )
        });

        let animating_flash = !reduced && (!flashes.is_empty() || !added.is_empty());
        let animating_chevron = !reduced
            && toggled_at.is_some_and(|s| at.saturating_duration_since(s) < TREE_CHEVRON_DURATION);
        if animating_flash || animating_chevron {
            motion::request_frame(window);
        }

        let q_folded = fold_text(self.query.trim());
        let mut flat_rows = Vec::new();
        if let Ok(val) = &self.parsed {
            flatten_json(
                self.root_name.to_string(),
                self.root_name.clone(),
                val,
                0,
                &self.expanded,
                &q_folded,
                &mut flat_rows,
            );
        }

        // Row entrances: (kind, index within the entrance, start) per row.
        let mut entering: Vec<Option<(RowEnter, usize, Instant)>> = vec![None; flat_rows.len()];
        if !reduced {
            let mut welcome_ix = 0;
            for (ix, row) in flat_rows.iter().enumerate() {
                if let Some(&started) = added.get(&row.path) {
                    entering[ix] = Some((RowEnter::WELCOME, welcome_ix, started));
                    welcome_ix += 1;
                }
            }
            match &opened {
                Some((t0, Opened::All)) => {
                    for (ix, slot) in entering.iter_mut().enumerate() {
                        slot.get_or_insert((RowEnter::EXPAND_ALL, ix, *t0));
                    }
                }
                Some((t0, Opened::Branch(path))) => {
                    if let Some(parent) = flat_rows.iter().position(|r| &r.path == path) {
                        let depth = flat_rows[parent].depth;
                        for (rel, ix) in (parent + 1..flat_rows.len())
                            .take_while(|&ix| flat_rows[ix].depth > depth)
                            .enumerate()
                        {
                            entering[ix].get_or_insert((RowEnter::BRANCH_OPEN, rel, *t0));
                        }
                    }
                }
                None => {}
            }
            let running = entering
                .iter()
                .flatten()
                .any(|(kind, i, t0)| kind.running_at(i + 1, *t0, at));
            if running {
                motion::request_frame(window);
            }
        }

        let key_rows: Rc<Vec<(SharedString, SharedString, bool, bool)>> = Rc::new(
            flat_rows
                .iter()
                .map(|r| {
                    (
                        r.path.clone(),
                        r.copy_text.clone(),
                        r.has_children,
                        r.expanded,
                    )
                })
                .collect(),
        );

        let viewer_id = self.id.clone();
        let hl_style = HighlightStyle {
            color: Some(t.focus_ring().into()),
            font_weight: Some(FontWeight::SEMIBOLD),
            ..Default::default()
        };

        let body = match &self.parsed {
            Err(err) => div()
                .p(px(14.0))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .text_color(c.error)
                .font_family(ty.mono_family)
                .text_size(px(ty.mono_size))
                .child(icon(Icon::Alert, 16.0, c.error))
                .child(format!(
                    "JSON inválido (byte {}): {}",
                    err.offset, err.message
                ))
                .into_any_element(),
            Ok(_) => {
                if flat_rows.is_empty() {
                    EmptyState::new(&t, "Sin coincidencias en el JSON")
                        .icon(Icon::Search)
                        .padding_y(16.0)
                        .into_any_element()
                } else {
                    let on_tog = self.on_toggle.clone();
                    let on_sel = self.on_select.clone();
                    let sel = self.selected.clone();
                    let query_raw = self.query.clone();
                    let copyable = self.copyable;
                    div()
                        .w_full()
                        .p(px(8.0))
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .font_family(ty.mono_family)
                        .text_size(px(ty.mono_size))
                        .children(flat_rows.into_iter().enumerate().map(|(ix, row)| {
                            let is_sel = sel.as_ref().is_some_and(|s| s == &row.path);
                            let mut bg = if is_sel {
                                t.selected_fill()
                            } else {
                                Rgba {
                                    r: 0.0,
                                    g: 0.0,
                                    b: 0.0,
                                    a: 0.0,
                                }
                            };
                            if let Some(&started) = flashes.get(&row.path) {
                                let p = motion::progress(started, FLASH_DURATION, at);
                                let fade = (1.0 - p).clamp(0.0, 1.0);
                                bg = if is_sel {
                                    motion::lerp(t.selected_fill(), c.accent, 0.28 * fade)
                                } else {
                                    let sf = t.selected_fill();
                                    Rgba {
                                        a: sf.a * fade,
                                        ..sf
                                    }
                                };
                            }

                            let key_color = if is_sel { t.on_selected() } else { c.text };
                            let val_color = if is_sel {
                                t.on_selected()
                            } else {
                                match row.kind {
                                    ValKind::String => c.success,
                                    ValKind::Number => c.accent,
                                    ValKind::Bool => c.warning,
                                    ValKind::Null | ValKind::Container => c.muted,
                                }
                            };
                            let hover_bg = Rgba {
                                a: TREE_HOVER_ALPHA,
                                ..c.text
                            };
                            let path_for_sel = row.path.clone();
                            let path_for_tog = row.path.clone();
                            let on_sel = on_sel.clone();
                            let on_tog = on_tog.clone();
                            let st_tog = state_entity.clone();
                            let next_open = !row.expanded;

                            let is_toggled_row = toggled_path
                                .as_ref()
                                .is_some_and(|tp| tp.as_ref() == row.path.as_ref());
                            let angle = tree_chevron_radians_at(
                                row.expanded,
                                if is_toggled_row { toggled_at } else { None },
                                at,
                            );

                            let mut el = div()
                                .id(ElementId::Name(SharedString::from(format!(
                                    "jv-row-{ix}-{}",
                                    row.path
                                ))))
                                .w_full()
                                .h(px(ROW_HEIGHT))
                                .px(px(6.0))
                                .rounded(px(Radius::PILL))
                                .bg(bg)
                                .cursor_pointer()
                                .hover(move |s| s.bg(hover_bg))
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(6.0))
                                .pl(px(6.0 + row.depth as f32 * 16.0));

                            if let Some((kind, i, started)) = entering[ix] {
                                let (dx, opacity) = kind.pose_at(i, started, at);
                                if opacity < 1.0 {
                                    el = el.relative().left(px(dx)).opacity(opacity);
                                }
                            }

                            if row.has_children {
                                el = el.child(
                                    div()
                                        .id(ElementId::Name(SharedString::from(format!(
                                            "jv-chev-{ix}-{}",
                                            row.path
                                        ))))
                                        .size(px(16.0))
                                        .flex_none()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(
                                            icon(Icon::ChevronRight, 12.0, c.muted)
                                                .with_transformation(Transformation::rotate(
                                                    radians(angle),
                                                )),
                                        )
                                        .on_click(move |_, window, cx| {
                                            st_tog.update(cx, |st, _| {
                                                st.toggled_at = Some(motion::now());
                                                st.toggled_path = Some(path_for_tog.clone());
                                            });
                                            if let Some(f) = &on_tog {
                                                f(path_for_tog.clone(), next_open, window, cx);
                                            }
                                            cx.stop_propagation();
                                        }),
                                );
                            } else {
                                el = el.child(div().size(px(16.0)).flex_none());
                            }

                            let key_text = SharedString::from(format!("{}:", row.key));
                            let key_ranges = if q_folded.is_empty() {
                                Vec::new()
                            } else {
                                highlight_match_ranges(key_text.as_ref(), query_raw.as_ref())
                            };
                            let key_el = div()
                                .flex_none()
                                .text_color(key_color)
                                .font_weight(FontWeight::MEDIUM)
                                .whitespace_nowrap()
                                .child(if key_ranges.is_empty() {
                                    key_text.into_any_element()
                                } else {
                                    StyledText::new(key_text)
                                        .with_highlights(
                                            key_ranges.into_iter().map(|r| (r, hl_style)),
                                        )
                                        .into_any_element()
                                });

                            let val_ranges = if q_folded.is_empty() {
                                Vec::new()
                            } else {
                                highlight_match_ranges(row.summary.as_ref(), query_raw.as_ref())
                            };
                            let val_text_el = div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_color(val_color)
                                .child(if val_ranges.is_empty() {
                                    row.summary.into_any_element()
                                } else {
                                    StyledText::new(row.summary)
                                        .with_highlights(
                                            val_ranges.into_iter().map(|r| (r, hl_style)),
                                        )
                                        .into_any_element()
                                });

                            let val_slot = div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(6.0))
                                .when_some(row.color_swatch, |d, swatch| {
                                    d.child(
                                        div()
                                            .size(px(12.0))
                                            .flex_none()
                                            .rounded(px(3.0))
                                            .border_1()
                                            .border_color(c.outline_soft)
                                            .bg(swatch),
                                    )
                                })
                                .child(val_text_el);

                            let row_copy_btn = if copyable {
                                let row_copy_id = ElementId::Name(SharedString::from(format!(
                                    "{}-row-copy-{}",
                                    viewer_id, row.path
                                )));
                                let path_for_copy = row.path.clone();
                                let st_for_copy = state_entity.clone();
                                let row_copied_at = active_row_copied
                                    .as_ref()
                                    .and_then(|(p, t0)| (p == &row.path).then_some(*t0));
                                Some(
                                    div()
                                        .id(ElementId::Name(SharedString::from(format!(
                                            "{viewer_id}-row-copy-wrap-{ix}-{}",
                                            row.path
                                        ))))
                                        .flex_none()
                                        .on_click(|_, _, cx| cx.stop_propagation())
                                        .child(
                                            CopyButton::new(row_copy_id, &t, row.copy_text)
                                                .size(ButtonSize::Sm)
                                                .focusable(false)
                                                .copied_at(row_copied_at)
                                                .on_copy(move |_, cx| {
                                                    st_for_copy.update(cx, |st, cx| {
                                                        st.trigger_row_copy(
                                                            path_for_copy.clone(),
                                                            cx,
                                                        );
                                                    });
                                                }),
                                        ),
                                )
                            } else {
                                None
                            };

                            el.child(key_el)
                                .child(val_slot)
                                .children(row_copy_btn)
                                .on_click(move |_, window, cx| {
                                    if let Some(f) = &on_sel {
                                        f(path_for_sel.clone(), window, cx);
                                    }
                                })
                        }))
                        .into_any_element()
                }
            }
        };

        let pretty_text = self
            .parsed
            .as_ref()
            .map(JsonValue::to_pretty_string)
            .unwrap_or_default();
        let copy_entity = state_entity.clone();

        let header = div()
            .w_full()
            .px(px(12.0))
            .py(px(8.0))
            .bg(c.surface_2)
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .child(
                div()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(c.text)
                    .whitespace_nowrap()
                    .child("JSON"),
            )
            .when(self.copyable && self.parsed.is_ok(), |d| {
                d.child(
                    CopyButton::new(
                        ElementId::Name(SharedString::from(format!("{}-copy-btn", self.id))),
                        &t,
                        pretty_text,
                    )
                    .copied_at(copied_at)
                    .on_copy(move |_, cx| {
                        copy_entity.update(cx, |st, cx| {
                            st.trigger_copy(cx);
                        });
                    }),
                )
            });

        let footer = self
            .selected
            .clone()
            .filter(|_| self.parsed.is_ok())
            .map(|path| {
                let path_copy_id =
                    ElementId::Name(SharedString::from(format!("{}-path-copy", self.id)));
                let path_entity = state_entity.clone();
                div()
                    .w_full()
                    .px(px(12.0))
                    .py(px(6.0))
                    .bg(c.surface_2)
                    .border_t_1()
                    .border_color(c.outline_soft)
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .font_family(ty.mono_family)
                            .text_size(px(ty.mono_size))
                            .text_color(c.muted)
                            .child(path.clone()),
                    )
                    .when(self.copyable, |d| {
                        d.child(
                            CopyButton::new(path_copy_id, &t, path)
                                .size(ButtonSize::Sm)
                                .copied_at(path_copied_at)
                                .on_copy(move |_, cx| {
                                    path_entity.update(cx, |st, cx| {
                                        st.trigger_path_copy(cx);
                                    });
                                }),
                        )
                    })
            });

        let handle = if self.focusable {
            Some(focus::handle(window, cx, &self.id))
        } else {
            None
        };
        let key_sel = self.selected.clone();
        let key_on_select = self.on_select.clone();
        let key_on_toggle = self.on_toggle.clone();
        let key_state = state_entity;
        let key_copyable = self.copyable;

        let container = layout_probe::mark(
            self.base
                .id(self.id.clone())
                .rounded(px(12.0))
                .bg(c.surface_1)
                .border_1()
                .border_color(c.outline_soft)
                .overflow_hidden()
                .on_key_down(move |ev: &KeyDownEvent, window, cx| {
                    let rows = &*key_rows;
                    if rows.is_empty() {
                        return;
                    }
                    if key_copyable
                        && (ev.keystroke.modifiers.control || ev.keystroke.modifiers.platform)
                        && ev.keystroke.key.eq_ignore_ascii_case("c")
                    {
                        if let Some(sel_path) = &key_sel
                            && let Some((path, text, _, _)) =
                                rows.iter().find(|(p, _, _, _)| p == sel_path)
                        {
                            cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
                            let path = path.clone();
                            key_state.update(cx, |st, cx| {
                                st.trigger_row_copy(path, cx);
                            });
                            cx.stop_propagation();
                        }
                        return;
                    }

                    let cur_ix = key_sel
                        .as_ref()
                        .and_then(|sel| rows.iter().position(|(p, _, _, _)| p == sel));

                    match ev.keystroke.key.as_str() {
                        "down" => {
                            let next = cur_ix.map(|i| (i + 1).min(rows.len() - 1)).unwrap_or(0);
                            if let Some(f) = &key_on_select {
                                f(rows[next].0.clone(), window, cx);
                            }
                            cx.stop_propagation();
                        }
                        "up" => {
                            let prev = cur_ix
                                .map(|i| i.saturating_sub(1))
                                .unwrap_or(rows.len() - 1);
                            if let Some(f) = &key_on_select {
                                f(rows[prev].0.clone(), window, cx);
                            }
                            cx.stop_propagation();
                        }
                        "right" => {
                            if let Some(i) = cur_ix {
                                let (path, _, has_kids, exp) = &rows[i];
                                if *has_kids && !*exp {
                                    key_state.update(cx, |st, _| {
                                        st.toggled_at = Some(motion::now());
                                        st.toggled_path = Some(path.clone());
                                    });
                                    if let Some(f) = &key_on_toggle {
                                        f(path.clone(), true, window, cx);
                                    }
                                } else if *has_kids
                                    && *exp
                                    && i + 1 < rows.len()
                                    && let Some(f) = &key_on_select
                                {
                                    f(rows[i + 1].0.clone(), window, cx);
                                }
                            }
                            cx.stop_propagation();
                        }
                        "left" => {
                            if let Some(i) = cur_ix {
                                let (path, _, has_kids, exp) = &rows[i];
                                if *has_kids && *exp {
                                    key_state.update(cx, |st, _| {
                                        st.toggled_at = Some(motion::now());
                                        st.toggled_path = Some(path.clone());
                                    });
                                    if let Some(f) = &key_on_toggle {
                                        f(path.clone(), false, window, cx);
                                    }
                                }
                            }
                            cx.stop_propagation();
                        }
                        "enter" => {
                            if let Some(i) = cur_ix {
                                let (path, _, has_kids, exp) = &rows[i];
                                if *has_kids {
                                    let next_open = !*exp;
                                    key_state.update(cx, |st, _| {
                                        st.toggled_at = Some(motion::now());
                                        st.toggled_path = Some(path.clone());
                                    });
                                    if let Some(f) = &key_on_toggle {
                                        f(path.clone(), next_open, window, cx);
                                    }
                                } else if let Some(f) = &key_on_select {
                                    f(path.clone(), window, cx);
                                }
                            }
                            cx.stop_propagation();
                        }
                        _ => {}
                    }
                })
                .child(header)
                .child(body)
                .children(footer),
            BoxKind::Region,
            "json_viewer",
            false,
        );

        focus::wire(container, handle, &self.id, 12.0, t.focus_ring())
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use gpui::{Context, TestAppContext};
    use mk_theme::Theme;

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::motion::testing::{
        FrameProbe, advance, assert_idle, freeze_clock, reduced_motion_override, render_frame,
    };
    use crate::testing::{open_window, press};

    #[test]
    fn parse_json_handles_objects_arrays_escapes_and_errors() {
        let src = r#"{"name": "Ada\nLovelace", "nums": [1, -2.5, true, null], "empty": {}}"#;
        let val = parse_json(src).unwrap();
        let nodes = json_to_tree(&val, "$");
        assert_eq!(nodes[0].children.len(), 3);
        assert_eq!(nodes[0].children[1].children.len(), 4);
        assert!(val.to_pretty_string().contains("Ada\\nLovelace"));
        assert!(parse_json("{invalid").is_err());
    }

    #[test]
    fn color_swatches_detect_css_colors_and_ignore_plain_words() {
        let val = parse_json(
            r##"{"hex":"#00AAFF","rgb":"rgb(18, 22, 30)","hsl":"hsl(210 100% 50%)","word":"bad","mode":"dark"}"##,
        )
        .unwrap();
        let mut expanded = HashSet::new();
        expanded.insert(SharedString::from("$"));
        let mut rows = Vec::new();
        flatten_json(
            "$".to_string(),
            SharedString::new_static("$"),
            &val,
            0,
            &expanded,
            "",
            &mut rows,
        );
        let swatch_of = |key: &str| {
            rows.iter()
                .find(|r| r.key.as_ref() == key)
                .and_then(|r| r.color_swatch)
        };
        assert!(swatch_of("hex").is_some());
        assert!(swatch_of("rgb").is_some());
        assert!(swatch_of("hsl").is_some());
        assert!(swatch_of("word").is_none());
        assert!(swatch_of("mode").is_none());
    }

    struct JsonHarness {
        json: String,
        expanded: HashSet<SharedString>,
        selected: Option<SharedString>,
        query: SharedString,
    }

    impl JsonHarness {
        fn sample() -> Self {
            let mut expanded = HashSet::new();
            expanded.insert(SharedString::from("$"));
            expanded.insert(SharedString::from("$.meta"));
            Self {
                json: r##"{"name":"motion-kit","version":7,"ok":true,"accent":"#00AAFF","meta":{"theme":"dark","null_val":null}}"##.to_string(),
                expanded,
                selected: Some(SharedString::from("$.meta.theme")),
                query: SharedString::default(),
            }
        }
    }

    impl gpui::Render for JsonHarness {
        fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let theme = Theme::dark();
            let this_tog = cx.entity();
            let this_sel = cx.entity();
            layout_probe::mark(
                div().size_full().p(px(12.0)).child(
                    JsonViewer::parse("jv-test", &theme, &self.json)
                        .expanded(self.expanded.clone())
                        .selected(self.selected.clone())
                        .query(self.query.clone())
                        .on_toggle(move |path, open, _, cx| {
                            this_tog.update(cx, |s, cx| {
                                if open {
                                    s.expanded.insert(path);
                                } else {
                                    s.expanded.remove(&path);
                                }
                                cx.notify();
                            });
                        })
                        .on_select(move |path, _, cx| {
                            this_sel.update(cx, |s, cx| {
                                s.selected = Some(path);
                                cx.notify();
                            });
                        }),
                ),
                BoxKind::Region,
                "root",
                false,
            )
        }
    }

    #[gpui::test]
    fn json_viewer_is_idle_and_passes_layout_audit(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let (_, vcx) = open_window(cx, |_, _| JsonHarness::sample());
        assert_idle(vcx);
        let frame = measure(vcx, 560.0, 420.0);
        let mut bad = Vec::new();
        let at = |s: &str| s.to_string();
        check_texts(&at, &frame.texts, true, &mut bad);
        audit_scene(&at, &frame, "root", &["root"], &mut bad);
        assert!(bad.is_empty(), "layout issues: {bad:?}");
    }

    #[gpui::test]
    fn json_viewer_flashes_on_value_change_and_respects_reduced_motion(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open_window(cx, |_, _| JsonHarness::sample());
        assert_idle(vcx);

        let probe = FrameProbe::start();
        view.update(vcx, |s, cx| {
            s.json = r##"{"name":"motion-kit","version":8,"ok":true,"accent":"#00AAFF","meta":{"theme":"oled","null_val":null},"extra":123}"##.to_string();
            cx.notify();
        });
        vcx.run_until_parked();
        assert!(probe.requested() > 0, "value flash must request frames");

        advance(Duration::from_millis(200));
        let mid = FrameProbe::start();
        render_frame(vcx);
        assert!(mid.requested() > 0, "flash still active at 200 ms");

        advance(Duration::from_millis(260));
        assert_idle(vcx);

        // Under reduced motion, value updates jump with 0 frames.
        let _r_off = reduced_motion_override(true);
        let red_probe = FrameProbe::start();
        view.update(vcx, |s, cx| {
            s.json = r##"{"name":"motion-kit","version":9,"ok":true,"accent":"#00AAFF","meta":{"theme":"light","null_val":null}}"##.to_string();
            cx.notify();
        });
        vcx.run_until_parked();
        red_probe.assert_none("value flash under reduced motion");
        assert_idle(vcx);
    }

    #[gpui::test]
    fn json_viewer_ctrl_c_copies_selected_row_and_search_passes_audit(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open_window(cx, |_, _| JsonHarness::sample());
        assert_idle(vcx);

        press(vcx, "tab ctrl-c");
        let clip = vcx.update(|_, cx| cx.read_from_clipboard().and_then(|i| i.text()));
        assert_eq!(clip.as_deref(), Some("dark"));

        advance(COPY_REVERT_DURATION + Duration::from_millis(50));
        assert_idle(vcx);

        view.update(vcx, |s, cx| {
            s.query = SharedString::from("accent");
            cx.notify();
        });
        vcx.run_until_parked();
        assert_idle(vcx);

        let frame = measure(vcx, 560.0, 360.0);
        let mut bad = Vec::new();
        let at = |s: &str| s.to_string();
        check_texts(&at, &frame.texts, true, &mut bad);
        audit_scene(&at, &frame, "root", &["root"], &mut bad);
        assert!(bad.is_empty(), "search layout issues: {bad:?}");
    }
}
