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

use std::collections::HashSet;
use std::rc::Rc;

use gpui::{
    App, Div, ElementId, FontWeight, IntoElement, ParentElement, RenderOnce, SharedString,
    StyleRefinement, Styled, Window, div, prelude::*, px,
};
use mk_icons::{Icon, icon};
use mk_theme::Theme;

use crate::copy_button::{CopyButton, CopyFeedback};
use crate::empty_state::EmptyState;
use crate::layout_probe::{self, BoxKind};
use crate::motion::{Interaction, state_layer};
use crate::tree_view::TreeNode;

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
    kind: ValKind,
    depth: usize,
    has_children: bool,
    expanded: bool,
}

fn json_matches(key: &str, val: &JsonValue, q: &str) -> bool {
    if q.is_empty() {
        return true;
    }
    if key.to_lowercase().contains(q) || value_summary(val).to_lowercase().contains(q) {
        return true;
    }
    match val {
        JsonValue::Array(items) => items
            .iter()
            .enumerate()
            .any(|(i, v)| json_matches(&format!("[{i}]"), v, q)),
        JsonValue::Object(entries) => entries.iter().any(|(k, v)| json_matches(k.as_ref(), v, q)),
        _ => false,
    }
}

fn flatten_json(
    path: String,
    key: SharedString,
    val: &JsonValue,
    depth: usize,
    expanded: &HashSet<SharedString>,
    q: &str,
    out: &mut Vec<JsonRow>,
) {
    if !json_matches(key.as_ref(), val, q) {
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
    let is_expanded = has_children && (!q.is_empty() || expanded.contains(&path_ss));
    out.push(JsonRow {
        path: path_ss,
        key,
        summary: value_summary(val),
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
                        q,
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
                        q,
                        out,
                    );
                }
            }
            _ => {}
        }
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
        let t = self.theme;
        let c = t.colors;
        let ty = t.typography;

        let copy_state = window.use_keyed_state(
            ElementId::NamedChild(Box::new(self.id.clone()), SharedString::new_static("copy")),
            cx,
            |_, _| CopyFeedback::default(),
        );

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
            Ok(val) => {
                let q = self.query.trim().to_lowercase();
                let mut rows = Vec::new();
                flatten_json(
                    self.root_name.to_string(),
                    self.root_name.clone(),
                    val,
                    0,
                    &self.expanded,
                    &q,
                    &mut rows,
                );
                if rows.is_empty() {
                    EmptyState::new(&t, "Sin coincidencias en el JSON")
                        .icon(Icon::Search)
                        .padding_y(16.0)
                        .into_any_element()
                } else {
                    let on_tog = self.on_toggle.clone();
                    let on_sel = self.on_select.clone();
                    let sel = self.selected.clone();
                    div()
                        .w_full()
                        .p(px(8.0))
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .font_family(ty.mono_family)
                        .text_size(px(ty.mono_size))
                        .children(rows.into_iter().enumerate().map(|(ix, row)| {
                            let is_sel = sel.as_ref().is_some_and(|s| s == &row.path);
                            let bg = if is_sel {
                                t.selected_fill()
                            } else {
                                gpui::Rgba {
                                    r: 0.0,
                                    g: 0.0,
                                    b: 0.0,
                                    a: 0.0,
                                }
                            };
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
                            let hover_bg = state_layer(c.surface_1, c.text, Interaction::Hover);
                            let path_for_sel = row.path.clone();
                            let path_for_tog = row.path.clone();
                            let on_sel = on_sel.clone();
                            let on_tog = on_tog.clone();
                            let next_open = !row.expanded;

                            let mut el = div()
                                .id(ElementId::Name(SharedString::from(format!(
                                    "jv-row-{ix}-{}",
                                    row.path
                                ))))
                                .w_full()
                                .h(px(26.0))
                                .px(px(6.0))
                                .rounded(px(6.0))
                                .bg(bg)
                                .cursor_pointer()
                                .hover(move |s| s.bg(hover_bg))
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(6.0))
                                .pl(px(6.0 + row.depth as f32 * 16.0));

                            if row.has_children {
                                let rot = if row.expanded {
                                    mk_icons::Rotation::Deg90
                                } else {
                                    mk_icons::Rotation::None
                                };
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
                                        .child(mk_icons::icon_rotated(
                                            Icon::ChevronRight,
                                            rot,
                                            12.0,
                                            c.muted,
                                        ))
                                        .on_click(move |_, window, cx| {
                                            if let Some(f) = &on_tog {
                                                f(path_for_tog.clone(), next_open, window, cx);
                                            }
                                        }),
                                );
                            } else {
                                el = el.child(div().size(px(16.0)).flex_none());
                            }

                            el.child(
                                div()
                                    .flex_none()
                                    .text_color(key_color)
                                    .font_weight(FontWeight::MEDIUM)
                                    .whitespace_nowrap()
                                    .child(format!("{}:", row.key)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_color(val_color)
                                    .child(row.summary),
                            )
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
        let copied_at = copy_state.read(cx).copied_at;
        let copy_entity = copy_state;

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
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(c.text)
                            .whitespace_nowrap()
                            .child("JSON"),
                    )
                    .when_some(self.selected.clone(), |d, path| {
                        d.child(
                            div()
                                .font_family(ty.mono_family)
                                .text_size(px(11.0))
                                .text_color(c.muted)
                                .whitespace_nowrap()
                                .child(path),
                        )
                    }),
            )
            .when(self.copyable && self.parsed.is_ok(), |d| {
                d.child(
                    CopyButton::new(
                        ElementId::NamedChild(
                            Box::new(self.id.clone()),
                            SharedString::new_static("copy-btn"),
                        ),
                        &t,
                        pretty_text,
                    )
                    .copied_at(copied_at)
                    .on_copy(move |_, cx| {
                        copy_entity.update(cx, |fb, cx| {
                            fb.schedule_revert(cx);
                        });
                    }),
                )
            });

        layout_probe::mark(
            self.base
                .id(self.id)
                .rounded(px(12.0))
                .bg(c.surface_1)
                .border_1()
                .border_color(c.outline_soft)
                .overflow_hidden()
                .child(header)
                .child(body),
            BoxKind::Region,
            "json_viewer",
            false,
        )
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Context, TestAppContext};
    use mk_theme::Theme;

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::motion::testing::{assert_idle, reduced_motion_override};
    use crate::testing::open_window;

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

    struct JsonHarness;

    impl gpui::Render for JsonHarness {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            let theme = Theme::dark();
            let mut expanded = HashSet::new();
            expanded.insert(SharedString::from("$"));
            expanded.insert(SharedString::from("$.meta"));
            layout_probe::mark(
                div().size_full().p(px(12.0)).child(
                    JsonViewer::parse(
                        "jv-test",
                        &theme,
                        r#"{"name":"motion-kit","version":7,"ok":true,"meta":{"theme":"dark","null_val":null}}"#,
                    )
                    .expanded(expanded)
                    .selected(Some(SharedString::from("$.meta.theme"))),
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
        let (_, vcx) = open_window(cx, |_, _| JsonHarness);
        assert_idle(vcx);
        let frame = measure(vcx, 560.0, 320.0);
        let mut bad = Vec::new();
        let at = |s: &str| s.to_string();
        check_texts(&at, &frame.texts, true, &mut bad);
        audit_scene(&at, &frame, "root", &["root"], &mut bad);
        assert!(bad.is_empty(), "layout issues: {bad:?}");
    }
}
