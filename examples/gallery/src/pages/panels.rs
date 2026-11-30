//! Paneles: a working mk_panels shell with three registered panels mounted in the sidebar and
//! right zones, and tab models listed as pills in the main zone.

use std::sync::atomic::{AtomicBool, Ordering};

use gpui::{
    AnyElement, AnyView, App, AppContext as _, Context, EventEmitter, FontWeight, IntoElement,
    Render, SharedString, Window, div, prelude::*, px,
};
use mk_icons::{FileIcon, file_icon};
use mk_panels::{
    CloseCheck, PanelCtx, PanelId, PanelProvider, PanelRegistry, PanelZone, RowStatus, TabEvent,
    TabHandle, TabIcon, TabModel, WidthClass,
};
use mk_theme::Theme;
use mk_ui::{Icon, IconButton, Pill, SectionLabel, SegmentedControl, StatusGlyph, icon};

use super::P;
use crate::app::Gallery;
use crate::i18n::Lang;

/// Language of the demo content. Panel providers and tab models have no access to the gallery
/// (that is the point of the contract), so the shell publishes the language here before it draws.
static ENGLISH: AtomicBool = AtomicBool::new(false);

/// Called by the page before it draws, so panels and tabs follow the ES / EN switch.
fn set_lang(l: Lang) {
    ENGLISH.store(l == Lang::En, Ordering::Relaxed);
}

/// The demo text in the current language.
fn tr(es: &'static str, en: &'static str) -> &'static str {
    if ENGLISH.load(Ordering::Relaxed) {
        en
    } else {
        es
    }
}

// ---------------------------------------------------------------------------------------------
// Panels
// ---------------------------------------------------------------------------------------------

const FILES: [(&str, &str); 7] = [
    ("Cargo.toml", "1.7 KB"),
    ("README.md", "8.5 KB"),
    ("main.rs", "3.1 KB"),
    ("app.rs", "14 KB"),
    ("theme.json", "2.2 KB"),
    ("shot.ps1", "2.9 KB"),
    ("logo.png", "12 KB"),
];

/// A panel view: what it shows depends on `ctx.width_class`, never on `ctx.zone`.
struct PanelView {
    kind: Kind,
    ctx: PanelCtx,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Files,
    Outline,
    Notes,
}

impl Render for PanelView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.ctx.theme;
        let c = t.colors;
        let roomy = self.ctx.width_class == WidthClass::Regular;
        let row = || {
            div()
                .h(px(28.0))
                .px(px(8.0))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .rounded(px(8.0))
                .text_size(px(13.0))
        };
        let body = div().flex().flex_col().gap(px(2.0));
        let body = match self.kind {
            Kind::Files => body.children(FILES.iter().map(|(name, size)| {
                row()
                    .child(file_icon(FileIcon::for_name(name), 16.0, c.muted))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .child(*name),
                    )
                    .when(roomy, |d| {
                        d.child(div().text_size(px(12.0)).text_color(c.muted).child(*size))
                    })
            })),
            Kind::Outline => body.children(
                [
                    (Icon::Snippet, "fn main", "12"),
                    (Icon::Layout, "struct Gallery", "48"),
                    (Icon::Plugin, "impl Render", "310"),
                    (Icon::Snippet, "fn header", "182"),
                    (Icon::Snippet, "fn sidebar", "290"),
                ]
                .into_iter()
                .map(|(ic, name, line)| {
                    row()
                        .child(icon(ic, 16.0, c.muted))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .font_family(t.typography.mono_family)
                                .text_size(px(12.0))
                                .child(name),
                        )
                        .when(roomy, |d| {
                            d.child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(c.muted)
                                    .child(format!("L{line}")),
                            )
                        })
                }),
            ),
            Kind::Notes => body.children(
                [
                    (
                        RowStatus::Done,
                        "Revisar el tema OLED",
                        "Check the OLED theme",
                    ),
                    (
                        RowStatus::Waiting,
                        "Capturas de la galería",
                        "Gallery screenshots",
                    ),
                    (RowStatus::Error, "Release en borrador", "Draft release"),
                ]
                .into_iter()
                .map(|(st, es, en)| {
                    row().child(StatusGlyph::new(&t, st)).child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .child(tr(es, en)),
                    )
                }),
            ),
        };
        div()
            .size_full()
            .p(px(if roomy { 8.0 } else { 4.0 }))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(body)
            .child(
                div()
                    .px(px(8.0))
                    .text_size(px(11.0))
                    .text_color(c.muted)
                    .child(if roomy {
                        "WidthClass::Regular"
                    } else {
                        "WidthClass::Compact"
                    }),
            )
    }
}

struct Provider {
    kind: Kind,
}

impl PanelProvider for Provider {
    fn id(&self) -> PanelId {
        PanelId::new(match self.kind {
            Kind::Files => "files",
            Kind::Outline => "outline",
            Kind::Notes => "notes",
        })
    }
    fn title(&self) -> SharedString {
        match self.kind {
            Kind::Files => tr("Archivos", "Files"),
            Kind::Outline => tr("Esquema", "Outline"),
            Kind::Notes => tr("Notas", "Notes"),
        }
        .into()
    }
    fn icon(&self) -> Icon {
        match self.kind {
            Kind::Files => Icon::Files,
            Kind::Outline => Icon::Map,
            Kind::Notes => Icon::Task,
        }
    }
    fn allowed_zones(&self) -> &'static [PanelZone] {
        match self.kind {
            Kind::Files => &[PanelZone::Sidebar, PanelZone::Right, PanelZone::Main],
            Kind::Outline => &[PanelZone::Right, PanelZone::Sidebar],
            Kind::Notes => &[PanelZone::Right, PanelZone::Sidebar],
        }
    }
    fn build(&self, ctx: PanelCtx, _window: &mut Window, cx: &mut App) -> AnyView {
        let kind = self.kind;
        cx.new(|_| PanelView { kind, ctx }).into()
    }
    /// Cheap re-targeting: keep the view, swap its context.
    fn context_changed(
        &self,
        view: &AnyView,
        ctx: &PanelCtx,
        _window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let Ok(v) = view.clone().downcast::<PanelView>() else {
            return false;
        };
        v.update(cx, |v, cx| {
            v.ctx = ctx.clone();
            cx.notify();
        });
        true
    }
}

/// Registers the demo panels (called once at start-up).
pub fn register(cx: &mut App) {
    let mut registry = PanelRegistry::default();
    registry.register(Provider { kind: Kind::Files });
    registry.register(Provider {
        kind: Kind::Outline,
    });
    registry.register(Provider { kind: Kind::Notes });
    cx.set_global(registry);
}

// ---------------------------------------------------------------------------------------------
// Tabs
// ---------------------------------------------------------------------------------------------

struct DocView {
    theme: Theme,
    /// `(es, en)` per line; code lines are the same in both.
    lines: Vec<(&'static str, &'static str)>,
}

impl Render for DocView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        div()
            .size_full()
            .p(px(16.0))
            .font_family(t.typography.mono_family)
            .text_size(px(12.5))
            .line_height(px(20.0))
            .text_color(t.colors.text)
            .flex()
            .flex_col()
            .children(self.lines.iter().enumerate().map(|(i, l)| {
                div()
                    .flex()
                    .flex_row()
                    .gap(px(16.0))
                    .whitespace_nowrap()
                    .child(
                        div()
                            .w(px(16.0))
                            .text_color(t.colors.outline)
                            .child(format!("{}", i + 1)),
                    )
                    .child(match tr(l.0, l.1) {
                        "" => " ",
                        line => line,
                    })
            }))
    }
}

struct DocTab {
    title: SharedString,
    icon: TabIcon,
    status: Option<RowStatus>,
    pinned: bool,
    body: gpui::Entity<DocView>,
}

impl EventEmitter<TabEvent> for DocTab {}

impl TabModel for DocTab {
    fn title(&self, _cx: &App) -> SharedString {
        self.title.clone()
    }
    fn icon(&self, _cx: &App) -> TabIcon {
        self.icon.clone()
    }
    fn status(&self, _cx: &App) -> Option<RowStatus> {
        self.status
    }
    fn content(&self, _cx: &App) -> AnyView {
        self.body.clone().into()
    }
    fn can_close(&self, _cx: &App) -> CloseCheck {
        if self.pinned {
            CloseCheck::Deny
        } else {
            CloseCheck::Allow
        }
    }
    fn theme_changed(&mut self, theme: Theme, cx: &mut Context<Self>) {
        self.body.update(cx, |b, cx| {
            b.theme = theme;
            cx.notify();
        });
    }
}

// ---------------------------------------------------------------------------------------------
// The shell
// ---------------------------------------------------------------------------------------------

/// A mounted panel: which provider, and the context its view was built for.
struct Mounted {
    id: PanelId,
    ctx: PanelCtx,
    view: AnyView,
}

pub struct PanelsDemo {
    theme: Theme,
    left: PanelId,
    right: PanelId,
    right_wide: bool,
    left_view: Option<Mounted>,
    right_view: Option<Mounted>,
    tabs: Vec<TabHandle>,
    closed: Vec<TabHandle>,
    active: usize,
}

impl PanelsDemo {
    pub fn new(theme: Theme, cx: &mut Context<Gallery>) -> Self {
        let doc = |title: &'static str,
                   icon: TabIcon,
                   status: Option<RowStatus>,
                   pinned: bool,
                   lines: Vec<(&'static str, &'static str)>,
                   cx: &mut Context<Gallery>| {
            let body = cx.new(|_| DocView { theme, lines });
            TabHandle::new(cx.new(|_| DocTab {
                title: title.into(),
                icon,
                status,
                pinned,
                body,
            }))
        };
        let tabs = vec![
            doc(
                "main.rs",
                TabIcon::Kind(Icon::Snippet),
                None,
                true,
                [
                    "fn main() {",
                    "    Application::new()",
                    "        .with_assets(mk_icons::Assets)",
                    "        .run(|cx| {",
                    "            mk_ui::init(cx);",
                    "            mk_gallery::open(cx);",
                    "        });",
                    "}",
                ]
                .map(|l| (l, l))
                .to_vec(),
                cx,
            ),
            doc(
                "README.md",
                TabIcon::Kind(Icon::Files),
                Some(RowStatus::Done),
                false,
                vec![
                    ("# motion-kit-gpui", "# motion-kit-gpui"),
                    ("", ""),
                    (
                        "Zonas separadas por tono, no por líneas.",
                        "Zones separated by tone, not by lines.",
                    ),
                    (
                        "Tarjetas que flotan. Pixel art como detalle.",
                        "Cards that float. Pixel art as a detail.",
                    ),
                ],
                cx,
            ),
            doc(
                "review",
                TabIcon::Kind(Icon::Review),
                Some(RowStatus::Waiting),
                false,
                vec![
                    (
                        "// TabModel: la pestaña es dueña de sus recursos.",
                        "// TabModel: the tab owns its resources.",
                    ),
                    (
                        "// Al cerrarla, el shell suelta la entidad y",
                        "// When it is closed, the shell drops the entity and",
                    ),
                    (
                        "// todo lo que posee se libera con ella.",
                        "// everything it owns is released with it.",
                    ),
                ],
                cx,
            ),
        ];
        Self {
            theme,
            left: PanelId::new("files"),
            right: PanelId::new("outline"),
            right_wide: false,
            left_view: None,
            right_view: None,
            tabs,
            closed: Vec::new(),
            active: 0,
        }
    }

    pub fn set_theme(&mut self, theme: Theme, cx: &mut App) {
        self.theme = theme;
        for tab in &self.tabs {
            tab.theme_changed(theme, cx);
        }
        for tab in &self.closed {
            tab.theme_changed(theme, cx);
        }
    }

    /// The view of `id` for `ctx`: kept when nothing changed, re-targeted in place through
    /// `context_changed`, or rebuilt.
    fn mount(
        slot: &mut Option<Mounted>,
        id: &PanelId,
        ctx: PanelCtx,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyView> {
        let provider = cx.global::<PanelRegistry>().get(id)?;
        if let Some(m) = slot.as_mut().filter(|m| &m.id == id) {
            if m.ctx == ctx {
                return Some(m.view.clone());
            }
            if provider.context_changed(&m.view, &ctx, window, cx) {
                m.ctx = ctx;
                return Some(m.view.clone());
            }
        }
        let view = provider.build(ctx.clone(), window, cx);
        *slot = Some(Mounted {
            id: id.clone(),
            ctx,
            view: view.clone(),
        });
        Some(view)
    }
}

impl Gallery {
    fn zone(
        &mut self,
        p: &P,
        zone: PanelZone,
        width: Option<f32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = p.t;
        let c = t.colors;
        let w = width.unwrap_or(p.width - 48.0);
        let ctx = PanelCtx::new(zone, WidthClass::from_width(w), t);
        let left = zone == PanelZone::Sidebar;
        let current = if left {
            self.panels.left.clone()
        } else {
            self.panels.right.clone()
        };
        let providers = cx.global::<PanelRegistry>().for_zone(zone);
        let view = {
            let slot = if left {
                &mut self.panels.left_view
            } else {
                &mut self.panels.right_view
            };
            PanelsDemo::mount(slot, &current, ctx, window, cx)
        };
        let picker =
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(px(4.0))
                .children(providers.iter().map(|prov| {
                    let id = prov.id();
                    let active = id == current;
                    Pill::compact(format!("zone-{:?}-{}", zone, id.as_str()), &t)
                        .icon(prov.icon())
                        .when(!left || w >= 200.0, |pl| pl.label(prov.title()))
                        .tooltip(prov.title())
                        .active(active)
                        .on_click(cx.listener(move |g, _, _, cx| {
                            if left {
                                g.panels.left = id.clone();
                            } else {
                                g.panels.right = id.clone();
                            }
                            cx.notify();
                        }))
                }));
        let label = if left {
            "PanelZone::Sidebar"
        } else {
            "PanelZone::Right"
        };
        div()
            .when_some(width, |d, w| d.w(px(w)).flex_none())
            .when(width.is_none(), |d| d.w_full())
            .h(px(360.0))
            .rounded(px(14.0))
            .bg(c.surface_1)
            .p(px(8.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .px(px(4.0))
                    .pt(px(2.0))
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(SectionLabel::new(&t, label))
                    .child(picker),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .rounded(px(10.0))
                    .bg(c.surface_0)
                    .overflow_hidden()
                    .children(view),
            )
            .into_any_element()
    }

    fn main_zone(&mut self, p: &P, cx: &mut Context<Self>) -> AnyElement {
        let t = p.t;
        let c = t.colors;
        let active = self
            .panels
            .active
            .min(self.panels.tabs.len().saturating_sub(1));
        let mut bar = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(4.0));
        for (ix, tab) in self.panels.tabs.iter().enumerate() {
            let info = tab.info(cx);
            let closable = tab.can_close(cx) == CloseCheck::Allow;
            let id = tab.id();
            let mut pill = Pill::new(format!("ptab-{ix}"), &t)
                .icon(info.icon.icon())
                .label(info.title.clone())
                .active(ix == active)
                .on_click(cx.listener(move |g, _, _, cx| {
                    g.panels.active = ix;
                    cx.notify();
                }));
            if let Some(st) = info.status {
                pill = pill.child(StatusGlyph::new(&t, st));
            }
            if closable {
                pill = pill.child(
                    IconButton::new(format!("ptab-close-{ix}"), &t, Icon::Close)
                        .size(18.0)
                        .icon_size(10.0)
                        .tooltip(p.tr("Cerrar", "Close"))
                        .on_click(cx.listener(move |g, _, _, cx| {
                            cx.stop_propagation();
                            if let Some(pos) = g.panels.tabs.iter().position(|t| t.id() == id) {
                                let tab = g.panels.tabs.remove(pos);
                                g.panels.closed.push(tab);
                                if g.panels.active >= g.panels.tabs.len() {
                                    g.panels.active = g.panels.tabs.len().saturating_sub(1);
                                }
                            }
                            cx.notify();
                        })),
                );
            }
            bar = bar.child(pill);
        }
        if !self.panels.closed.is_empty() {
            bar = bar.child(
                IconButton::new("ptab-reopen", &t, Icon::Plus)
                    .size(28.0)
                    .tooltip(p.tr("Reabrir pestaña", "Reopen tab"))
                    .on_click(cx.listener(|g, _, _, cx| {
                        if let Some(tab) = g.panels.closed.pop() {
                            g.panels.tabs.push(tab);
                            g.panels.active = g.panels.tabs.len() - 1;
                        }
                        cx.notify();
                    })),
            );
        }
        let content = self.panels.tabs.get(active).map(|tab| tab.content(cx));
        div()
            .flex_1()
            .min_w(px(220.0))
            .h(px(360.0))
            .rounded(px(14.0))
            .bg(c.surface_1)
            .p(px(8.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .px(px(4.0))
                    .pt(px(2.0))
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(SectionLabel::new(&t, "PanelZone::Main · TabModel"))
                    .child(bar),
            )
            .child(
                div()
                    .id("ptab-content")
                    .flex_1()
                    .min_h_0()
                    .rounded(px(10.0))
                    .bg(c.surface_0)
                    .overflow_scroll()
                    .children(content),
            )
            .into_any_element()
    }

    pub fn page_panels(
        &mut self,
        p: &P,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        set_lang(p.l);
        let t = p.t;
        let c = t.colors;
        let stacked = p.width < 760.0;
        let inner = p.width - 48.0;
        let right_w = if self.panels.right_wide { 340.0 } else { 240.0 };
        let (left_w, right_w) = if stacked {
            (None, None)
        } else {
            (Some(200.0), Some(right_w))
        };
        let left = self.zone(p, PanelZone::Sidebar, left_w, window, cx);
        let main = self.main_zone(p, cx);
        let right = self.zone(p, PanelZone::Right, right_w, window, cx);
        let shell = if stacked {
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(left)
                .child(main)
                .child(right)
        } else {
            div()
                .flex()
                .flex_row()
                .gap(px(8.0))
                .child(left)
                .child(main)
                .child(right)
        };
        let width_switch = SegmentedControl::new(
            "panels-width",
            &t,
            [
                p.tr("Derecha 240 px", "Right 240 px"),
                p.tr("Derecha 340 px", "Right 340 px"),
            ],
        )
        .compact(true)
        .track(c.surface_2)
        .selected(usize::from(self.panels.right_wide))
        .on_change({
            let this = cx.entity();
            move |ix, _, cx| {
                this.update(cx, |g, cx| {
                    g.panels.right_wide = ix == 1;
                    cx.notify();
                })
            }
        });
        let stage = div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(12.0))
                    .when(!stacked, |d| d.child(width_switch))
                    .child(
                        p.caption(p.tr(
                            "Por debajo de 320 px un panel es Compact; por encima, Regular.",
                            "Below 320 px a panel is Compact; above, Regular.",
                        ))
                        .flex_1()
                        .min_w(px(200.0)),
                    ),
            )
            .child(div().w(px(inner)).child(shell));

        let registry = cx.global::<PanelRegistry>();
        let table = div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .children(registry.all().map(|prov| {
                let zones = prov
                    .allowed_zones()
                    .iter()
                    .map(|z| format!("{z:?}"))
                    .collect::<Vec<_>>()
                    .join(" · ");
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(12.0))
                    .px(px(12.0))
                    .py(px(8.0))
                    .rounded(px(10.0))
                    .bg(c.surface_2)
                    .child(icon(prov.icon(), 16.0, c.text))
                    .child(
                        div()
                            .w(px(96.0))
                            .font_weight(FontWeight::MEDIUM)
                            .child(prov.title()),
                    )
                    .child(
                        div()
                            .w(px(150.0))
                            .font_family(t.typography.mono_family)
                            .text_size(px(12.0))
                            .text_color(c.muted)
                            .child(format!("PanelId(\"{}\")", prov.id())),
                    )
                    .child(p.caption(zones))
            }));
        p.page(
            p.tr("Paneles", "Panels"),
            "mk_panels",
            p.tr(
                "El contrato de paneles en marcha. Tres PanelProvider registrados en un PanelRegistry se montan en las zonas que permiten; las pestañas del centro son TabModel pintadas como píldoras. Ningún panel sabe dónde vive: se adapta a su WidthClass.",
                "The panel contract running. Three PanelProviders registered in a PanelRegistry mount in the zones they allow; the tabs in the middle are TabModels painted as pills. No panel knows where it lives: it adapts to its WidthClass.",
            ),
            vec![
                p.example(
                    p.tr("Shell de ejemplo", "Example shell"),
                    Some(p.tr(
                        "Elige qué panel va en cada zona, cambia el ancho de la derecha y cierra o reabre pestañas (main.rs está fijada: can_close devuelve Deny).",
                        "Pick which panel goes in each zone, change the right width and close or reopen tabs (main.rs is pinned: can_close returns Deny).",
                    )),
                    stage,
                    None,
                ),
                p.example(
                    p.tr("Registro", "Registry"),
                    Some(p.tr(
                        "Se instala una vez al arrancar como global de gpui.",
                        "Installed once at start-up as a gpui global.",
                    )),
                    table,
                    Some("panels"),
                ),
            ],
        )
    }
}
