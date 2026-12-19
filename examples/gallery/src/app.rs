//! The gallery shell: header (language, theme, accent), sidebar navigation, the page area, the
//! "copied" toast and the keyboard shortcuts.

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::time::Duration;

use gpui::{
    AnyElement, App, ClickEvent, ClipboardItem, Context, Entity, FocusHandle, FontWeight,
    IntoElement, KeyBinding, Render, ScrollHandle, SharedString, Window, actions, div, point,
    prelude::*, px,
};
use mk_theme::{Mode, Theme, parse_hex, rgb};
use mk_ui::{
    Icon, IconButton, MultiSelect, Pill, Placement, Popover, ScrollArea, SectionLabel,
    SegmentedControl, Select, SwatchRow, TagInput, TextField, TextFieldEvent, icon,
};

use crate::i18n::Lang;
use crate::nav::{Page, Section};
use crate::pages::{Demo, panels::PanelsDemo};

actions!(gallery, [NextPage, PrevPage, ToggleSidebar]);

/// Key context of the gallery root.
const CONTEXT: &str = "MkGallery";

/// Below this window width the sidebar collapses behind the header button.
pub const COLLAPSE_BELOW: f32 = 960.0;
/// Width of the sidebar.
const SIDEBAR_W: f32 = 236.0;

/// The motion-kit accent presets offered in the header.
pub const ACCENTS: [u32; 6] = [0x00AAFF, 0x7FCB8F, 0xBC8CE8, 0xE0B96A, 0xE8707B, 0x4FC9D6];

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("alt-down", NextPage, Some(CONTEXT)),
        KeyBinding::new("alt-up", PrevPage, Some(CONTEXT)),
        KeyBinding::new("ctrl-b", ToggleSidebar, Some(CONTEXT)),
    ]);
}

/// Start-up options (the CLI flags).
#[derive(Clone, Debug)]
pub struct Options {
    pub page: Page,
    pub mode: Mode,
    pub lang: Lang,
    pub accent: u32,
    /// Opens the page's overlay (select list, popover) for captures.
    pub open: bool,
}

pub struct Gallery {
    pub theme: Theme,
    pub mode: Mode,
    pub accent: u32,
    pub lang: Lang,
    pub page: Page,
    focus: FocusHandle,
    sidebar_open: bool,
    accent_open: bool,
    accent_field: Entity<TextField>,
    scroll: ScrollHandle,
    nav_scroll: ScrollHandle,
    toast: Option<SharedString>,
    toast_gen: usize,
    /// The code block whose copy button shows the check.
    pub copied: Option<SharedString>,
    /// Text inputs and selects that must follow the theme.
    pub fields: Vec<Entity<TextField>>,
    pub selects: Vec<Entity<Select>>,
    pub demo: Demo,
    pub multi_selects: Vec<Entity<MultiSelect>>,
    pub tag_inputs: Vec<Entity<TagInput>>,
    pub panels: PanelsDemo,
    /// Per-page state that does not need the theme (see [`Gallery::state`]).
    page_state: HashMap<TypeId, Box<dyn Any>>,
}

impl Gallery {
    pub fn new(opts: &Options, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let theme = Theme::for_mode(opts.mode).with_accent(opts.accent);
        let accent_field = cx.new(|cx| {
            TextField::new(theme, cx)
                .monospace(true)
                .placeholder("#RRGGBB")
                .with_text(&hex(opts.accent))
        });
        cx.subscribe(&accent_field, |g, field, ev: &TextFieldEvent, cx| {
            if !matches!(ev, TextFieldEvent::Changed | TextFieldEvent::Submit) {
                return;
            }
            let text = field.read(cx).text().trim().to_string();
            let parsed = parse_hex(&text).filter(|_| text.trim_start_matches('#').len() == 6);
            match parsed {
                Some(v) => {
                    field.update(cx, |f, cx| f.set_error(None::<SharedString>, cx));
                    g.set_accent(v, false, cx);
                }
                None if *ev == TextFieldEvent::Submit || text.len() >= 7 => {
                    let msg = g.lang.t("Usa #RRGGBB", "Use #RRGGBB");
                    field.update(cx, |f, cx| f.set_error(Some(msg), cx));
                }
                None => {}
            }
        })
        .detach();

        let mut fields = vec![accent_field.clone()];
        let mut selects = Vec::new();
        let demo = Demo::new(theme, &mut fields, &mut selects, cx);
        let multi_selects = vec![
            demo.multi.clone(),
            demo.multi_empty.clone(),
            demo.multi_disabled.clone(),
            demo.multi_max.clone(),
            demo.multi_sm.clone(),
            demo.multi_lg.clone(),
            demo.multi_outlined.clone(),
        ];
        let tag_inputs = vec![
            demo.tags.clone(),
            demo.tags_suggest.clone(),
            demo.tags_disabled.clone(),
            demo.tags_max.clone(),
            demo.tags_lg.clone(),
        ];
        let panels = PanelsDemo::new(theme, cx);
        let focus = cx.focus_handle();
        window.focus(&focus);
        Self {
            theme,
            mode: opts.mode,
            accent: opts.accent,
            lang: opts.lang,
            page: opts.page,
            focus,
            sidebar_open: false,
            accent_open: false,
            accent_field,
            scroll: ScrollHandle::new(),
            nav_scroll: ScrollHandle::new(),
            toast: None,
            toast_gen: 0,
            copied: None,
            fields,
            selects,
            demo,
            multi_selects,
            tag_inputs,
            panels,
            page_state: HashMap::new(),
        }
    }

    /// The state of a page, created with `Default` the first time it is asked for. Each page keeps
    /// its own struct here, so adding a page does not touch [`Demo`]. Entities that must follow the
    /// theme (text fields, selects) still go through [`Demo`].
    pub fn state<T: Default + 'static>(&mut self) -> &mut T {
        self.page_state
            .entry(TypeId::of::<T>())
            .or_insert_with(|| Box::new(T::default()))
            .downcast_mut::<T>()
            .unwrap_or_else(|| unreachable!("page state is keyed by its own type"))
    }

    /// Opens the overlay of the current page (select list, popover): `--open`.
    pub fn open_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.page.def().open {
            Some(open) => open(self, window, cx),
            None => self.accent_open = true,
        }
        cx.notify();
    }

    pub fn set_page(&mut self, page: Page, cx: &mut Context<Self>) {
        if self.page != page {
            self.page = page;
            self.scroll.set_offset(point(px(0.0), px(0.0)));
            self.demo.popover_open = false;
        }
        self.sidebar_open = false;
        cx.notify();
    }

    fn apply_theme(&mut self, cx: &mut Context<Self>) {
        self.theme = Theme::for_mode(self.mode).with_accent(self.accent);
        let t = self.theme;
        for f in &self.fields {
            f.update(cx, |f, cx| f.set_theme(t, cx));
        }
        for s in &self.selects {
            s.update(cx, |s, cx| s.set_theme(t, cx));
        }
        for m in &self.multi_selects {
            m.update(cx, |m, cx| m.set_theme(t, cx));
        }
        for tag in &self.tag_inputs {
            tag.update(cx, |tag, cx| tag.set_theme(t, cx));
        }
        self.demo.data_table.update(cx, |d, cx| d.set_theme(t, cx));
        self.panels.set_theme(t, cx);
        cx.notify();
    }

    pub fn set_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        self.mode = mode;
        self.apply_theme(cx);
    }

    /// `sync_field`: write the value into the hex field (a swatch click); false while typing in it.
    pub fn set_accent(&mut self, accent: u32, sync_field: bool, cx: &mut Context<Self>) {
        self.accent = accent & 0xFF_FFFF;
        if sync_field {
            let text = hex(self.accent);
            self.accent_field.update(cx, |f, cx| {
                f.set_text(&text, cx);
                f.set_error(None::<SharedString>, cx);
            });
        }
        self.apply_theme(cx);
    }

    /// Copies `text` and shows the toast; `key` marks the code block (or tile) that was copied.
    pub fn copy(&mut self, text: String, key: SharedString, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
        let first = text.lines().next().unwrap_or_default();
        let shown = if text.lines().count() > 1 {
            format!(
                "{} · {} {}",
                key,
                text.lines().count(),
                self.lang.t("líneas", "lines")
            )
        } else {
            first.to_string()
        };
        self.toast = Some(format!("{} {}", self.lang.t("Copiado", "Copied"), shown).into());
        self.copied = Some(key);
        self.toast_gen += 1;
        let gen_now = self.toast_gen;
        // One-shot timer: nothing runs once the toast is gone.
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1600))
                .await;
            let _ = this.update(cx, |g, cx| {
                if g.toast_gen == gen_now {
                    g.toast = None;
                    g.copied = None;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// Click handler that copies `text` (code blocks, color tiles, icon tiles).
    pub fn copy_on_click(
        this: &Entity<Self>,
        text: impl Into<String>,
        key: impl Into<SharedString>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let this = this.clone();
        let text: String = text.into();
        let key: SharedString = key.into();
        move |_, _, cx| {
            let (text, key) = (text.clone(), key.clone());
            this.update(cx, |g, cx| g.copy(text, key, cx));
        }
    }

    // --- shell ---------------------------------------------------------------------------

    fn header(&mut self, narrow: bool, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let c = t.colors;
        let l = self.lang;
        let this = cx.entity();

        let brand = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(10.0))
            .min_w_0()
            .child(icon(Icon::Layout, 20.0, c.accent))
            .child(
                div()
                    .text_size(px(15.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .whitespace_nowrap()
                    .child("motion-kit"),
            )
            .when(!narrow, |d| {
                d.child(
                    div()
                        .px(px(8.0))
                        .h(px(20.0))
                        .flex()
                        .items_center()
                        .rounded(px(6.0))
                        .bg(c.surface_2)
                        .text_size(px(11.0))
                        .text_color(c.muted)
                        .whitespace_nowrap()
                        .child(concat!("gpui · v", env!("CARGO_PKG_VERSION"))),
                )
            });

        let menu = IconButton::new("hdr-menu", &t, Icon::SidebarLeft)
            .active(self.sidebar_open)
            .tooltip(l.t("Navegación (Ctrl+B)", "Navigation (Ctrl+B)"))
            .on_click(cx.listener(|g, _, _, cx| {
                g.sidebar_open = !g.sidebar_open;
                cx.notify();
            }));

        let lang = SegmentedControl::new("hdr-lang", &t, ["ES", "EN"])
            .compact(true)
            .track(c.surface_1)
            .selected(usize::from(self.lang == Lang::En))
            .on_change({
                let this = this.clone();
                move |ix, _, cx| {
                    this.update(cx, |g, cx| {
                        g.lang = if ix == 1 { Lang::En } else { Lang::Es };
                        cx.notify();
                    })
                }
            });

        let mode_ix = match self.mode {
            Mode::Light => 0,
            Mode::Dark => 1,
            Mode::Oled => 2,
        };
        let theme_switch = SegmentedControl::new(
            "hdr-theme",
            &t,
            [l.t("Claro", "Light"), l.t("Oscuro", "Dark"), "OLED"],
        )
        .compact(narrow)
        .track(c.surface_1)
        .selected(mode_ix)
        .on_change({
            let this = this.clone();
            move |ix, _, cx| {
                let mode = [Mode::Light, Mode::Dark, Mode::Oled][ix.min(2)];
                this.update(cx, |g, cx| g.set_mode(mode, cx))
            }
        });

        let accent_ix = ACCENTS.iter().position(|a| *a == self.accent);
        let accent_pop = Popover::new("hdr-accent", &t)
            .open(self.accent_open)
            .placement(Placement::BottomEnd)
            .width(248.0)
            .on_dismiss({
                let this = this.clone();
                move |_, cx| {
                    this.update(cx, |g, cx| {
                        g.accent_open = false;
                        cx.notify();
                    })
                }
            })
            .trigger(
                Pill::new("hdr-accent-trigger", &t)
                    .active(self.accent_open)
                    .tooltip(l.t("Color de acento", "Accent color"))
                    .on_click(cx.listener(|g, _, _, cx| {
                        g.accent_open = !g.accent_open;
                        cx.notify();
                    }))
                    .child(div().size(px(12.0)).rounded_full().bg(c.accent))
                    .when(!narrow, |p| {
                        p.child(
                            div()
                                .font_family(t.typography.mono_family)
                                .text_size(px(12.0))
                                .child(hex(self.accent)),
                        )
                    })
                    .child(icon(Icon::ChevronDown, 12.0, c.muted)),
            )
            .child(SectionLabel::new(&t, l.t("Acento", "Accent")))
            .child(
                div().py(px(6.0)).child(
                    SwatchRow::new("hdr-swatch", &t, ACCENTS.map(rgb))
                        .surface(c.surface_2)
                        .selected(accent_ix)
                        .on_select({
                            move |ix, _, cx| {
                                this.update(cx, |g, cx| g.set_accent(ACCENTS[ix], true, cx))
                            }
                        }),
                ),
            )
            .child(SectionLabel::new(
                &t,
                l.t("Hex personalizado", "Custom hex"),
            ))
            .child(div().pt(px(4.0)).child(self.accent_field.clone()))
            .child(
                div()
                    .pt(px(8.0))
                    .text_size(px(11.0))
                    .text_color(c.muted)
                    .child(l.t(
                        "Theme::with_accent deriva accent_strong con contraste ≥ 4,5:1.",
                        "Theme::with_accent derives accent_strong with ≥ 4.5:1 contrast.",
                    )),
            );

        div()
            .flex_none()
            .h(px(56.0))
            .px(px(if narrow { 12.0 } else { 20.0 }))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(12.0))
            .when(narrow, |d| d.child(menu))
            .child(brand)
            .child(div().flex_1())
            .child(lang)
            .child(theme_switch)
            // The popover root aligns itself to the start: center it in a wrapper.
            .child(div().flex().items_center().child(accent_pop))
            .into_any_element()
    }

    fn sidebar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let c = t.colors;
        let l = self.lang;
        let mut list = div()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .px(px(12.0))
            .pb(px(16.0));
        for section in Section::ALL {
            list = list.child(
                div()
                    .pt(px(14.0))
                    .pb(px(6.0))
                    .px(px(12.0))
                    .child(SectionLabel::new(&t, section.title(l)).uppercase(true)),
            );
            for page in Page::all().filter(|p| p.section() == section) {
                list = list.child(
                    Pill::new(format!("nav-{}", page.id()), &t)
                        .full_width(true)
                        .passthrough(true)
                        .label(page.label(l))
                        .active(self.page == page)
                        .on_click(cx.listener(move |g, _, _, cx| g.set_page(page, cx))),
                );
            }
        }
        ScrollArea::new("sidebar", &t)
            .track_scroll(self.nav_scroll.clone())
            .w(px(SIDEBAR_W))
            .flex_none()
            .h_full()
            .min_h_0()
            .bg(c.bg)
            .child(list)
            .into_any_element()
    }

    fn toast_layer(&self) -> Option<AnyElement> {
        let text = self.toast.clone()?;
        let t = self.theme;
        let c = t.colors;
        Some(
            div()
                .absolute()
                .bottom(px(24.0))
                .left(px(0.0))
                .right(px(0.0))
                .flex()
                .justify_center()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .px(px(14.0))
                        .h(px(36.0))
                        .rounded(px(10.0))
                        .bg(c.surface_3)
                        .border_1()
                        .border_color(c.outline_soft)
                        .shadow_lg()
                        .text_size(px(13.0))
                        .text_color(c.text)
                        .child(icon(Icon::Check, 16.0, c.accent))
                        .child(div().whitespace_nowrap().child(text)),
                )
                .into_any_element(),
        )
    }
}

impl Render for Gallery {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let c = t.colors;
        let width = f32::from(window.viewport_size().width);
        let narrow = width < COLLAPSE_BELOW;
        let header = self.header(narrow, cx);
        let page = self.render_page(width, narrow, window, cx);

        let content = div()
            .id("content")
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(c.surface_0)
            .rounded(px(16.0))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(page);

        let body = div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_row()
            .relative()
            .pr(px(if narrow { 8.0 } else { 12.0 }))
            .pb(px(if narrow { 8.0 } else { 12.0 }))
            .when(narrow, |d| d.pl(px(8.0)))
            .when(!narrow, |d| d.child(self.sidebar(cx)))
            .child(content)
            .when(narrow && self.sidebar_open, |d| {
                let sidebar = self.sidebar(cx);
                d.child(
                    div()
                        .absolute()
                        .top(px(0.0))
                        .left(px(0.0))
                        .bottom(px(0.0))
                        .right(px(0.0))
                        .flex()
                        .flex_row()
                        .child(
                            div()
                                .h_full()
                                .min_h_0()
                                .bg(c.bg)
                                .rounded_r(px(16.0))
                                .shadow_lg()
                                .child(sidebar),
                        )
                        .child(div().id("scrim").flex_1().h_full().bg(c.scrim).on_click(
                            cx.listener(|g, _, _, cx| {
                                g.sidebar_open = false;
                                cx.notify();
                            }),
                        )),
                )
            });

        div()
            .size_full()
            .relative()
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|g, _: &NextPage, _, cx| g.set_page(g.page.next(), cx)))
            .on_action(cx.listener(|g, _: &PrevPage, _, cx| g.set_page(g.page.prev(), cx)))
            .on_action(cx.listener(|g, _: &ToggleSidebar, _, cx| {
                g.sidebar_open = !g.sidebar_open;
                cx.notify();
            }))
            .bg(c.bg)
            .text_color(c.text)
            .font_family(t.typography.ui_family)
            .text_size(px(13.0))
            .flex()
            .flex_col()
            .child(header)
            .child(body)
            .children(self.toast_layer())
    }
}

/// `0x00AAFF` -> `"#00AAFF"`.
pub fn hex(v: u32) -> String {
    format!("#{:06X}", v & 0xFF_FFFF)
}

/// Hex of a theme color (alpha ignored).
pub fn hex_of(c: gpui::Rgba) -> String {
    let ch = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    hex((ch(c.r) << 16) | (ch(c.g) << 8) | ch(c.b))
}

#[cfg(test)]
mod tests {
    use gpui::{Modifiers, ScrollDelta, ScrollWheelEvent, TestAppContext, TouchPhase};

    use super::*;

    fn open_gallery(
        cx: &mut TestAppContext,
        page: Page,
    ) -> (Entity<Gallery>, &mut gpui::VisualTestContext) {
        cx.update(|cx| {
            mk_ui::init(cx);
            bind_keys(cx);
            crate::pages::panels::register(cx);
        });
        let opts = Options {
            page,
            mode: Mode::Dark,
            lang: Lang::Es,
            accent: 0x00AAFF,
            open: false,
        };
        let (view, vcx) = cx.add_window_view(|window, cx| Gallery::new(&opts, window, cx));
        vcx.update(|window, _| {
            window.activate_window();
            window.refresh();
        });
        vcx.run_until_parked();
        (view, vcx)
    }

    #[test]
    fn hex_round_trips_theme_colors() {
        assert_eq!(hex(0xAAFF), "#00AAFF");
        assert_eq!(hex_of(rgb(0x005EEB)), "#005EEB");
        let t = Theme::dark();
        assert_eq!(hex_of(t.colors.accent), "#00AAFF");
    }

    #[gpui::test]
    fn renders_every_page_without_panicking(cx: &mut TestAppContext) {
        let (view, vcx) = open_gallery(cx, Page::FIRST);
        for page in Page::all() {
            vcx.update(|window, cx| {
                view.update(cx, |g, cx| g.set_page(page, cx));
                window.refresh();
            });
            vcx.run_until_parked();
        }
    }

    #[gpui::test]
    fn tree_view_and_json_viewer_search_inputs_do_not_panic(cx: &mut TestAppContext) {
        let tree_page = Page::from_id("tree-view").unwrap_or(Page::FIRST);
        let json_page = Page::from_id("json-viewer").unwrap_or(Page::FIRST);

        let (view, vcx) = open_gallery(cx, tree_page);
        let tree_tf = vcx.update(|_, cx| {
            view.update(cx, |g, _| {
                g.state::<crate::pages::components::tree_view::TreeViewPageState>()
                    .search
                    .clone()
            })
        });
        let tree_tf = tree_tf.unwrap_or_else(|| panic!("tree-view search field must exist"));
        vcx.update(|_, cx| {
            tree_tf.update(cx, |tf, cx| tf.set_text("crates", cx));
        });
        vcx.run_until_parked();

        vcx.update(|window, cx| {
            view.update(cx, |g, cx| g.set_page(json_page, cx));
            window.refresh();
        });
        vcx.run_until_parked();

        let json_tf = vcx.update(|_, cx| {
            view.update(cx, |g, _| {
                g.state::<crate::pages::components::json_viewer::JsonViewerPageState>()
                    .search
                    .clone()
            })
        });
        let json_tf = json_tf.unwrap_or_else(|| panic!("json-viewer search field must exist"));
        vcx.update(|_, cx| {
            json_tf.update(cx, |tf, cx| tf.set_text("tokens", cx));
        });
        vcx.run_until_parked();
    }

    #[gpui::test]
    fn sidebar_scroll_wheel_over_nav_pill_scrolls_navbar(cx: &mut TestAppContext) {
        let (view, vcx) = open_gallery(cx, Page::FIRST);
        let pill_bounds = vcx
            .debug_bounds("nav-button")
            .unwrap_or_else(|| panic!("nav-button bounds missing"));
        let before = vcx.read(|cx| view.read(cx).nav_scroll.offset().y);
        vcx.simulate_event(ScrollWheelEvent {
            position: pill_bounds.center(),
            delta: ScrollDelta::Pixels(point(px(0.0), px(-180.0))),
            modifiers: Modifiers::none(),
            touch_phase: TouchPhase::Moved,
        });
        vcx.run_until_parked();
        let after = vcx.read(|cx| view.read(cx).nav_scroll.offset().y);
        assert!(
            after < before,
            "sidebar should scroll when wheeling over a nav Pill ({after:?} vs {before:?})"
        );
    }

    /// The lote 11 pages must keep their short labels (titles, chips, amounts, status) on a single
    /// row at the integrator's capture width; a wrapped label is the bug this guards.
    #[gpui::test]
    fn l11_pages_keep_short_labels_on_one_row(cx: &mut TestAppContext) {
        let cases: [(&str, &[&str]); 4] = [
            (
                "slide-confirm",
                &[
                    "Tu pedido",
                    "3 artículos",
                    "1.249,00 MXN",
                    "Pago seguro · 3 artículos",
                ],
            ),
            ("hold-button", &["Factura #2041", "12 KB"]),
            ("star-rating", &["Sin valorar"]),
            ("pie-chart", &["Ingresos"]),
        ];
        for (id, expected) in cases {
            let page = Page::from_id(id).unwrap_or(Page::FIRST);
            let (_view, vcx) = open_gallery(cx, page);
            vcx.simulate_resize(gpui::size(px(2500.0), px(1600.0)));
            vcx.run_until_parked();
            gpui::text_probe::start();
            vcx.update(|window, _| window.refresh());
            vcx.run_until_parked();
            let texts = gpui::text_probe::take();
            for label in expected {
                let text = texts
                    .iter()
                    .find(|t| t.text == *label)
                    .unwrap_or_else(|| panic!("`{label}` is not painted on `{id}`"));
                assert_eq!(text.rows, 1, "`{label}` wraps on `{id}`");
                assert!(!text.broke_a_word, "`{label}` breaks a word on `{id}`");
            }
        }
    }

    /// The `chat` page at the two reference widths: short panel labels stay on one row and no text
    /// is split mid-word.
    #[gpui::test]
    fn chat_page_short_labels_stay_on_one_row(cx: &mut TestAppContext) {
        let page = Page::from_id("chat").unwrap_or(Page::FIRST);
        let (_view, vcx) = open_gallery(cx, page);
        let expected = [
            "Tema del chat",
            "Colores",
            "Medidas",
            "Fondo",
            "Aura",
            "Personalizar",
            "Restablecer",
            "Aura en espera",
        ];
        for (w, h) in [(1280.0, 900.0), (1920.0, 1080.0)] {
            vcx.simulate_resize(gpui::size(px(w), px(h)));
            vcx.run_until_parked();
            gpui::text_probe::start();
            vcx.update(|window, _| window.refresh());
            vcx.run_until_parked();
            let texts = gpui::text_probe::take();
            for label in expected {
                if let Some(text) = texts.iter().find(|t| t.text == label) {
                    assert_eq!(text.rows, 1, "`{label}` wraps at {w} px");
                    assert!(!text.broke_a_word, "`{label}` breaks a word at {w} px");
                }
            }
            for text in &texts {
                assert!(
                    !text.broke_a_word,
                    "`{}` breaks a word at {w} px",
                    text.text
                );
            }
        }
    }
    /// The chat box fills its column (regression: a `w_full` box collapsed to ~470 px).
    #[gpui::test]
    fn chat_box_fills_its_column(cx: &mut TestAppContext) {
        let page = Page::from_id("chat").unwrap_or(Page::FIRST);
        let (_view, vcx) = open_gallery(cx, page);
        for (w, h) in [(1280.0, 900.0), (1920.0, 1080.0)] {
            vcx.simulate_resize(gpui::size(px(w), px(h)));
            vcx.run_until_parked();
            vcx.update(|window, _| window.refresh());
            vcx.run_until_parked();
            let boxed = vcx.debug_bounds("chat-demo-box").map(|b| b.size.width);
            let column = vcx.debug_bounds("chat-demo-column").map(|b| b.size.width);
            assert!(boxed.is_some(), "chat box painted at {w} px");
            assert_eq!(boxed, column, "chat box width at {w} px");
        }
    }

    /// The chat-background page (demo controls and the "Personalizar" panel) must keep its short
    /// labels on one row at the integrator's capture width: a wrapped label is the bug this guards.
    #[gpui::test]
    fn chat_background_keeps_labels_on_one_row(cx: &mut TestAppContext) {
        let expected = [
            "Variante",
            "Preset",
            "Paleta",
            "Capas",
            "Velocidad",
            "Suavidad",
            "Grano",
            "Sigue al puntero",
            "Pausa",
            "Energía",
            "Ocupado",
            "Personalizar",
            "27 ajustes en vivo · todo el API",
            "Restablecer",
            "variant",
            "energy",
            "grainStrength",
            "saturate",
        ];
        let page = Page::from_id("chat-background").unwrap_or(Page::FIRST);
        let (_view, vcx) = open_gallery(cx, page);
        // The integrator captures at 1280 and 1920 px.
        for width in [1280.0_f32, 1920.0] {
            vcx.simulate_resize(gpui::size(px(width), px(1600.0)));
            vcx.run_until_parked();
            gpui::text_probe::start();
            vcx.update(|window, _| window.refresh());
            vcx.run_until_parked();
            let texts = gpui::text_probe::take();
            for label in expected {
                let text = texts.iter().find(|t| t.text == label).unwrap_or_else(|| {
                    panic!("`{label}` is not painted on chat-background at {width}px")
                });
                assert_eq!(
                    text.rows, 1,
                    "`{label}` wraps on chat-background at {width}px"
                );
                assert!(
                    !text.broke_a_word,
                    "`{label}` breaks a word on chat-background at {width}px"
                );
            }
            // The "Personalizar" grid must use its two columns at both capture widths.
            let row_y = |label: &str| {
                f32::from(
                    texts
                        .iter()
                        .find(|t| t.text == label)
                        .unwrap_or_else(|| {
                            panic!("`{label}` is not painted on chat-background at {width}px")
                        })
                        .bounds
                        .origin
                        .y,
                )
            };
            assert!(
                (row_y("variant") - row_y("preset")).abs() < 2.0,
                "the Personalizar panel must use two columns at {width}px"
            );
        }
    }
}
