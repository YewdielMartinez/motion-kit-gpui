//! The pages, the demo state they share and the building blocks every page uses (page header,
//! example card, state cell, code block).

pub mod components;
pub mod customize;
pub mod foundations;
pub mod icons;
pub mod motion;
pub mod panels;
pub mod registry;

use gpui::{
    AnyElement, Context, Entity, FontWeight, HighlightStyle, IntoElement, SharedString, StyledText,
    Window, div, prelude::*, px,
};
use mk_theme::Theme;
use mk_ui::{
    Gap, IconButton, MultiSelect, MultiSelectOption, MultiSelectSize, MultiSelectVariant, Segments,
    Select, SelectOption, SelectionGroup, TagInput, TagInputSize, TextArea, TextField,
    TextFieldEvent,
};

use crate::app::Gallery;
use crate::code::{Tok, highlight, snippet};
use crate::i18n::Lang;
use crate::nav::Page;

/// Ids of the controls drawn in their "keyboard focus" state (the ring is forced, no input needed).
pub const FORCED_RINGS: &[&str] = &[
    "btn-focus",
    "act-focus",
    "lb-focus",
    "ns-focus",
    "tb-focus-1",
    "bc-focus-0",
    "pg-focus-3",
    "steps-next-focus",
    "rs-handle-focus",
    "sv-handle-focus",
    "tv-focus",
    "cb-copy-focus",
    "pill-focus",
    "ib-focus",
    "cp-focus",
    "sb-focus",
    "bell-focus",
    "bb-focus",
    "chip-focus",
    "seg-focus-1",
    "tabs-focus-1",
    "tg-focus",
    "sl-focus",
    "bs-focus",
    "eq-focus",
    "pbtn-focus",
    "sw-focus-1",
    "ck-focus",
    "rg-focus-1",
    "rc-focus-1",
    "fc-focus",
    "sel-focus-trigger",
    "status-pill-focus",
    "save-retry-focus",
    "async-retry-focus",
    "disc-focus",
    "tp-focus-1",
    "cs-focus",
    "ca-focus",
    "cf-focus",
    "cpk-focus",
    "ch-focus",
    "ctt-focus",
    "rm-focus",
    "pie-focus",
    "radar-focus",
];

/// Paragraphs of the selectable text demo.
pub const SELECTABLE: [(&str, &str); 3] = [
    (
        "El texto de gpui 0.2.2 no se puede seleccionar. SelectableText añade selección real: arrastrar, doble clic (palabra) y triple clic (párrafo).",
        "Text in gpui 0.2.2 cannot be selected. SelectableText adds real selection: drag, double click (word) and triple click (paragraph).",
    ),
    (
        "Una selección cruza párrafos porque todos comparten un SelectionGroup. Ctrl+A selecciona todo y Ctrl+C copia.",
        "A selection spans paragraphs because they all share one SelectionGroup. Ctrl+A selects everything and Ctrl+C copies.",
    ),
    (
        "No cuesta nada en reposo: solo trabaja mientras el puntero interactúa.",
        "It costs nothing at rest: it only works while the pointer interacts.",
    ),
];

/// State of every live example (what the caller of a stateless component owns).
pub struct Demo {
    pub tf_name: Entity<TextField>,
    pub tf_empty: Entity<TextField>,
    pub tf_mono: Entity<TextField>,
    pub tf_secret: Entity<TextField>,
    pub tf_frozen: Entity<TextField>,
    pub tf_error: Entity<TextField>,
    pub tf_invalid: Entity<TextField>,
    pub ta_notes: Entity<TextArea>,
    pub icon_search: Entity<TextField>,
    pub select: Entity<Select>,
    pub select_empty: Entity<Select>,
    pub select_disabled: Entity<Select>,
    pub select_long: Entity<Select>,
    pub select_focus: Entity<Select>,
    pub multi: Entity<MultiSelect>,
    pub multi_empty: Entity<MultiSelect>,
    pub multi_disabled: Entity<MultiSelect>,
    pub multi_max: Entity<MultiSelect>,
    pub multi_sm: Entity<MultiSelect>,
    pub multi_lg: Entity<MultiSelect>,
    pub multi_outlined: Entity<MultiSelect>,
    pub tags: Entity<TagInput>,
    pub tags_suggest: Entity<TagInput>,
    pub tags_disabled: Entity<TagInput>,
    pub tags_max: Entity<TagInput>,
    pub tags_lg: Entity<TagInput>,
    pub data_table: Entity<mk_ui::DataTable>,
    pub selection: SelectionGroup,
    pub selection_lang: Option<Lang>,
    pub tab: usize,
    pub nav: usize,
    pub rail: usize,
    pub seg: usize,
    pub seg_view: usize,
    pub toggles: [bool; 3],
    pub volume: f32,
    pub opacity: f32,
    pub swatch: usize,
    pub checks: [bool; 2],
    pub density: usize,
    pub radio_row: usize,
    pub row_sel: usize,
    pub popover_open: bool,
    pub popover_end_open: bool,
    pub focus_card: usize,
    pub list_scroll: mk_ui::UniformListScrollHandle,
    pub meter: f32,
}

impl Demo {
    pub fn new(
        t: Theme,
        fields: &mut Vec<Entity<TextField>>,
        selects: &mut Vec<Entity<Select>>,
        cx: &mut Context<Gallery>,
    ) -> Self {
        let tf_name = cx.new(|cx| {
            TextField::new(t, cx)
                .placeholder("Nombre del preset")
                .with_text("Workbench")
        });
        let tf_empty = cx.new(|cx| TextField::new(t, cx).placeholder("Nombre del preset"));
        let tf_mono = cx.new(|cx| {
            TextField::new(t, cx).monospace(true).with_text(
                "C:\\Users\\someone\\projects\\motion-kit-gpui\\crates\\mk_ui\\src\\text_field\\element.rs",
            )
        });
        let tf_secret = cx.new(|cx| TextField::new(t, cx).password(true).with_text("hunter2"));
        let tf_frozen = cx.new(|cx| {
            TextField::new(t, cx)
                .read_only(true)
                .with_text("settings.toml")
        });
        let tf_error = cx.new(|cx| TextField::new(t, cx).with_text("feat/ui kit"));
        tf_error.update(cx, |f, cx| {
            f.set_error(Some("Los nombres de rama no llevan espacios"), cx)
        });
        let tf_invalid = cx.new(|cx| TextField::new(t, cx).with_text("solo borde"));
        tf_invalid.update(cx, |f, cx| f.set_invalid(true, cx));
        let ta_notes = cx.new(|cx| {
            TextArea::area(t, cx)
                .placeholder("Nota para quien revisa")
                .with_text("Revisar cómo se borran los presets.\nSi falla, abrir un issue.")
                .lines(2, 5)
        });
        let icon_search = cx.new(|cx| TextField::new(t, cx).placeholder("Buscar icono…"));
        cx.subscribe(&icon_search, |_, _, ev: &TextFieldEvent, cx| {
            if *ev == TextFieldEvent::Changed {
                cx.notify();
            }
        })
        .detach();
        // Live validation of the "empty" field: the error shows while it is blank after typing.
        cx.subscribe(&tf_empty, |_, field, ev: &TextFieldEvent, cx| {
            if *ev == TextFieldEvent::Changed {
                let blank = field.read(cx).is_blank();
                field.update(cx, |f, cx| f.set_error(blank.then_some("Obligatorio"), cx));
            }
        })
        .detach();
        fields.extend([
            tf_name.clone(),
            tf_empty.clone(),
            tf_mono.clone(),
            tf_secret.clone(),
            tf_frozen.clone(),
            tf_error.clone(),
            tf_invalid.clone(),
            ta_notes.clone(),
            icon_search.clone(),
        ]);

        let theme_options = || {
            [
                SelectOption::new("system", "Sistema"),
                SelectOption::new("dark", "Oscuro").detail("recomendado"),
                SelectOption::new("light", "Claro"),
                SelectOption::new("oled", "OLED").disabled(true),
            ]
        };
        let select = cx.new(|cx| {
            Select::new("sel-basic", t, cx)
                .options(theme_options())
                .with_value("dark")
                .width(240.0)
        });
        let select_empty = cx.new(|cx| {
            Select::new("sel-empty", t, cx)
                .options(theme_options())
                .placeholder("Elige un tema")
                .width(240.0)
        });
        let select_disabled = cx.new(|cx| {
            Select::new("sel-off", t, cx)
                .options(theme_options())
                .with_value("system")
                .disabled(true)
                .width(240.0)
        });
        let select_focus = cx.new(|cx| {
            Select::new("sel-focus", t, cx)
                .options(theme_options())
                .with_value("light")
                .width(240.0)
        });
        let select_long = cx.new(|cx| {
            Select::new("sel-long", t, cx)
                .options((0..120).map(|i| {
                    SelectOption::new(
                        format!("font-{i}"),
                        format!("Una familia tipográfica con un nombre larguísimo, número {i}"),
                    )
                }))
                .with_value("font-7")
                .max_w(300.0)
        });
        selects.extend([
            select.clone(),
            select_empty.clone(),
            select_disabled.clone(),
            select_focus.clone(),
            select_long.clone(),
        ]);

        let multi_options = || {
            vec![
                MultiSelectOption::new("design", "Diseño").group("Disciplinas"),
                MultiSelectOption::new("motion", "Movimiento").group("Disciplinas"),
                MultiSelectOption::new("frontend", "Frontend").group("Ingeniería"),
                MultiSelectOption::new("backend", "Backend").group("Ingeniería"),
                MultiSelectOption::new("rust", "Rust").group("Lenguajes"),
                MultiSelectOption::new("gpui", "GPUI").group("Lenguajes"),
                MultiSelectOption::new("docs", "Documentación").group("Otros"),
                MultiSelectOption::new("qa", "QA")
                    .group("Otros")
                    .hint("pruebas"),
                MultiSelectOption::new("legacy", "Legacy").disabled(true),
            ]
        };
        let multi = cx.new(|cx| {
            MultiSelect::new("ms-basic", t, cx)
                .options(multi_options())
                .value(["design", "motion", "rust"])
                .max(5)
                .width(340.0)
        });
        let multi_empty = cx.new(|cx| {
            MultiSelect::new("ms-empty", t, cx)
                .options(multi_options())
                .placeholder("Buscar disciplinas…")
                .width(340.0)
        });
        let multi_disabled = cx.new(|cx| {
            MultiSelect::new("ms-off", t, cx)
                .options(multi_options())
                .value(["rust"])
                .disabled(true)
                .width(340.0)
        });
        let multi_max = cx.new(|cx| {
            MultiSelect::new("ms-max", t, cx)
                .options(multi_options())
                .value(["design", "motion"])
                .max(3)
                .width(340.0)
        });
        let multi_sm = cx.new(|cx| {
            MultiSelect::new("ms-sm", t, cx)
                .options(multi_options())
                .value(["rust"])
                .size(MultiSelectSize::Sm)
                .width(300.0)
        });
        let multi_lg = cx.new(|cx| {
            MultiSelect::new("ms-lg", t, cx)
                .options(multi_options())
                .value(["rust", "gpui"])
                .size(MultiSelectSize::Lg)
                .width(340.0)
        });
        let multi_outlined = cx.new(|cx| {
            MultiSelect::new("ms-outlined", t, cx)
                .options(multi_options())
                .value(["design"])
                .variant(MultiSelectVariant::Outlined)
                .width(340.0)
        });
        let tag_suggestions = || {
            [
                "rust",
                "gpui",
                "motion-kit",
                "desktop",
                "accesible",
                "windows",
                "rendimiento",
            ]
        };
        let tags = cx.new(|cx| {
            TagInput::new("tag-basic", t, cx)
                .suggestions(tag_suggestions())
                .value(["rust", "gpui"])
                .max(6)
                .width(340.0)
        });
        let tags_suggest = cx.new(|cx| {
            TagInput::new("tag-suggest", t, cx)
                .suggestions(tag_suggestions())
                .placeholder("Escribe para ver sugerencias…")
                .width(340.0)
        });
        let tags_disabled = cx.new(|cx| {
            TagInput::new("tag-off", t, cx)
                .suggestions(tag_suggestions())
                .value(["rust"])
                .disabled(true)
                .width(340.0)
        });
        let tags_max = cx.new(|cx| {
            TagInput::new("tag-max", t, cx)
                .suggestions(tag_suggestions())
                .value(["uno", "dos"])
                .max(2)
                .width(340.0)
        });
        let data_table = cx.new(|cx| crate::pages::components::data_table::build(t, cx));
        let tags_lg = cx.new(|cx| {
            TagInput::new("tag-lg", t, cx)
                .suggestions(tag_suggestions())
                .value(["rust", "gpui"])
                .size(TagInputSize::Lg)
                .width(340.0)
        });

        let selection = SelectionGroup::new(cx);
        Self {
            tf_name,
            tf_empty,
            tf_mono,
            tf_secret,
            tf_frozen,
            tf_error,
            tf_invalid,
            ta_notes,
            icon_search,
            select,
            select_empty,
            select_disabled,
            select_long,
            select_focus,
            multi,
            multi_empty,
            multi_disabled,
            multi_max,
            multi_sm,
            multi_lg,
            multi_outlined,
            tags,
            tags_suggest,
            tags_disabled,
            tags_max,
            tags_lg,
            data_table,
            selection,
            selection_lang: None,
            tab: 0,
            nav: 1,
            rail: 0,
            seg: 1,
            seg_view: 0,
            toggles: [true, false, true],
            volume: 35.0,
            opacity: 80.0,
            swatch: 0,
            checks: [true, false],
            density: 1,
            radio_row: 1,
            row_sel: 1,
            popover_open: false,
            popover_end_open: false,
            focus_card: 0,
            list_scroll: mk_ui::UniformListScrollHandle::new(),
            meter: 0.55,
        }
    }

    /// Loads the selectable paragraphs in `lang` (once per language change).
    pub fn sync_selection(&mut self, lang: Lang) {
        if self.selection_lang == Some(lang) {
            return;
        }
        self.selection_lang = Some(lang);
        let mut segs = Segments::new();
        for (es, en) in SELECTABLE {
            segs.push(lang.t(es, en), Gap::Block);
        }
        self.selection.set_segments(segs);
        self.selection.clear();
    }
}

/// What every page builder needs: theme, language, the gallery entity and the layout width.
#[derive(Clone)]
pub struct P {
    pub t: Theme,
    pub l: Lang,
    pub this: Entity<Gallery>,
    /// The page being rendered (its registry entry gives the title and section).
    pub current: Page,
    pub copied: Option<SharedString>,
    /// Width of the page column (content area minus padding).
    pub width: f32,
    /// Device pixels per logical pixel.
    pub scale: f32,
}

impl P {
    pub fn tr(&self, es: &'static str, en: &'static str) -> &'static str {
        self.l.t(es, en)
    }

    /// Scaffold of the page being rendered: section eyebrow and title from the registry, then the
    /// lead paragraph and the blocks.
    pub fn section_page(&self, lead: &'static str, blocks: Vec<AnyElement>) -> AnyElement {
        self.page(
            self.current.section().title(self.l),
            self.current.label(self.l),
            lead,
            blocks,
        )
    }

    /// Page scaffold: eyebrow (section), title, lead paragraph and the blocks.
    pub fn page(
        &self,
        eyebrow: &'static str,
        title: impl Into<SharedString>,
        lead: &'static str,
        blocks: Vec<AnyElement>,
    ) -> AnyElement {
        let c = self.t.colors;
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(28.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(c.accent)
                            .child(eyebrow),
                    )
                    .child(
                        div()
                            .text_size(px(28.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .line_height(px(34.0))
                            .child(title.into()),
                    )
                    .child(
                        div()
                            .max_w(px(680.0))
                            .text_size(px(14.0))
                            .line_height(px(22.0))
                            .text_color(c.muted)
                            .child(lead),
                    ),
            )
            .children(blocks)
            .into_any_element()
    }

    /// One example: title, optional note, a card with the live stage and (optionally) its code.
    pub fn example(
        &self,
        title: &'static str,
        note: Option<&'static str>,
        stage: impl IntoElement,
        code: Option<&'static str>,
    ) -> AnyElement {
        let c = self.t.colors;
        div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .text_size(px(15.0))
                            .font_weight(FontWeight::MEDIUM)
                            .child(title),
                    )
                    .when_some(note, |d, n| {
                        d.child(
                            div()
                                .max_w(px(680.0))
                                .text_size(px(13.0))
                                .line_height(px(20.0))
                                .text_color(c.muted)
                                .child(n),
                        )
                    }),
            )
            .child(
                div()
                    .rounded(px(16.0))
                    .bg(c.surface_1)
                    .flex()
                    .flex_col()
                    .child(div().p(px(24.0)).child(stage))
                    .when_some(code, |d, key| d.child(self.code_block(key))),
            )
            .into_any_element()
    }

    /// The highlighted snippet `key` with its copy button.
    pub fn code_block(&self, key: &'static str) -> AnyElement {
        let t = self.t;
        let c = t.colors;
        let ansi = |i: usize| mk_theme::rgb(t.terminal.ansi[i]);
        let style = |tok: Tok| {
            let color = match tok {
                Tok::Keyword => ansi(5),
                Tok::Type => ansi(4),
                Tok::Str => ansi(2),
                Tok::Num => ansi(3),
                Tok::Comment => c.outline,
            };
            HighlightStyle {
                color: Some(color.into()),
                ..Default::default()
            }
        };
        let text = snippet(key);
        let lines = text.lines().map(|line| {
            let shown: SharedString = if line.is_empty() {
                " ".into()
            } else {
                line.to_string().into()
            };
            let hl = highlight(line)
                .into_iter()
                .map(|(r, tok)| (r, style(tok)))
                .collect::<Vec<_>>();
            div()
                .h(px(20.0))
                .whitespace_nowrap()
                .child(StyledText::new(shown).with_highlights(hl))
        });
        let copied = self.copied.as_ref().is_some_and(|k| k.as_ref() == key);
        let copy = IconButton::new(
            format!("copy-{key}"),
            &t,
            if copied {
                mk_ui::Icon::Check
            } else {
                mk_ui::Icon::Copy
            },
        )
        .size(28.0)
        .tooltip(self.tr("Copiar código", "Copy code"))
        .on_click(Gallery::copy_on_click(&self.this, text.clone(), key));
        div()
            .m(px(6.0))
            .mt(px(0.0))
            .rounded(px(12.0))
            .bg(c.bg)
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .pl(px(16.0))
                    .pr(px(6.0))
                    .pt(px(6.0))
                    .child(
                        div()
                            .text_size(px(11.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(c.muted)
                            .child("Rust"),
                    )
                    .child(copy),
            )
            .child(
                div()
                    .id(SharedString::from(format!("code-{key}")))
                    .overflow_x_scroll()
                    .px(px(16.0))
                    .pb(px(14.0))
                    .font_family(t.typography.mono_family)
                    .text_size(px(12.5))
                    .line_height(px(20.0))
                    .text_color(c.text)
                    .children(lines),
            )
            .into_any_element()
    }

    /// A control with its state caption under it.
    pub fn cell(&self, label: &'static str, el: impl IntoElement) -> AnyElement {
        let c = self.t.colors;
        div()
            .flex_none()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(10.0))
            .child(
                div()
                    .min_h(px(36.0))
                    .flex()
                    .flex_col()
                    .justify_center()
                    .child(div().flex_none().flex().child(el)),
            )
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(c.muted)
                    .whitespace_nowrap()
                    .child(label),
            )
            .into_any_element()
    }

    /// A wrapping row of cells.
    pub fn row(&self, gap: f32) -> gpui::Div {
        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_start()
            .gap(px(gap))
    }

    /// Small muted text.
    pub fn caption(&self, text: impl Into<SharedString>) -> gpui::Div {
        div()
            .text_size(px(12.0))
            .text_color(self.t.colors.muted)
            .child(text.into())
    }
}

impl Gallery {
    pub fn render_page(
        &mut self,
        window_w: f32,
        narrow: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let pad = if narrow { 24.0 } else { 40.0 };
        let area = if narrow {
            window_w - 16.0
        } else {
            window_w - 236.0 - 12.0
        };
        let width = (area - pad * 2.0).clamp(280.0, 1000.0);
        let p = P {
            t: self.theme,
            l: self.lang,
            this: cx.entity(),
            current: self.page,
            copied: self.copied.clone(),
            width,
            scale: window.scale_factor(),
        };
        let render = self.page.def().render;
        let page = render(self, &p, window, cx);
        div()
            .w_full()
            .flex()
            .justify_center()
            .px(px(pad))
            .pt(px(if narrow { 24.0 } else { 36.0 }))
            .pb(px(64.0))
            .child(div().w_full().max_w(px(1000.0)).child(page))
            .into_any_element()
    }
}
