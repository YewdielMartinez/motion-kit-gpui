//! Componentes: one page per mk_ui component, with every variant and state live.

use gpui::{
    AnyElement, App, ClickEvent, Context, Entity, FontWeight, IntoElement, Rgba, Window, div,
    prelude::*, px,
};
use mk_theme::rgb;
use mk_ui::{
    ActionSize, Button, Card, CardTone, Checkbox, DitherMeter, DropZone, EmptyState, FocusCard,
    GhostButton, Icon, IconButton, ListRow, Pill, Placement, Popover, RadioGroup, RadioRow,
    Rotation, RowStatus, SectionLabel, Segment, SegmentedControl, SelectableText, SettingRow,
    Slider, Spinner, StatusGlyph, SwatchRow, Toggle, Tooltip, VirtualList,
};

use super::{Demo, P, SELECTABLE};
use crate::app::Gallery;
use crate::nav::Page;

/// Callback that updates the demo state with the value a control reports.
fn upd<A: 'static>(
    this: &Entity<Gallery>,
    f: impl Fn(&mut Demo, A) + 'static,
) -> impl Fn(A, &mut Window, &mut App) + 'static {
    let this = this.clone();
    move |v, _, cx| {
        this.update(cx, |g, cx| {
            f(&mut g.demo, v);
            cx.notify();
        })
    }
}

/// Click callback that updates the demo state.
fn click(
    this: &Entity<Gallery>,
    f: impl Fn(&mut Demo) + 'static,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let this = this.clone();
    move |_, _, cx| {
        this.update(cx, |g, cx| {
            f(&mut g.demo);
            cx.notify();
        })
    }
}

fn noop(_: &ClickEvent, _: &mut Window, _: &mut App) {}

const ROWS: [(&str, &str, &str, &str, RowStatus); 6] = [
    (
        "Refactor del parser",
        "Parser refactor",
        "kit · feat/parser",
        "49m",
        RowStatus::Working,
    ),
    (
        "Panel de procesos",
        "Process panel",
        "kit · procs",
        "12m",
        RowStatus::Waiting,
    ),
    (
        "Barra de estado al kit",
        "Status bar into the kit",
        "kit · main",
        "2h",
        RowStatus::Done,
    ),
    (
        "Costes por rama",
        "Costs per branch",
        "kit · billing",
        "3m",
        RowStatus::Error,
    ),
    (
        "Persistencia del layout",
        "Layout persistence",
        "kit · store",
        "1h",
        RowStatus::Done,
    ),
    (
        "Visor con resaltado",
        "Viewer with highlighting",
        "kit · viewer",
        "8m",
        RowStatus::Waiting,
    ),
];

impl Gallery {
    pub fn page_component(&mut self, page: Page, p: &P, cx: &mut Context<Self>) -> AnyElement {
        let eyebrow = p.tr("Componentes", "Components");
        let (lead, blocks) = match page {
            Page::Button => self.c_button(p),
            Page::ActionButton => self.c_action(p),
            Page::Pill => self.c_pill(p),
            Page::IconButton => self.c_icon_button(p),
            Page::Segmented => self.c_segmented(p),
            Page::Toggle => self.c_toggle(p),
            Page::Slider => self.c_slider(p),
            Page::Swatch => self.c_swatch(p),
            Page::Checkbox => self.c_checkbox(p),
            Page::Select => self.c_select(p, cx),
            Page::TextField => self.c_text_field(p),
            Page::Tooltip => self.c_tooltip(p),
            Page::Popover => self.c_popover(p),
            Page::List => self.c_list(p),
            Page::SettingRow => self.c_setting_row(p),
            Page::Card => self.c_card(p),
            Page::Meter => self.c_meter(p),
            Page::Status => self.c_status(p),
            Page::EmptyState => self.c_empty(p),
            Page::DropZone => self.c_drop(p),
            Page::FocusCard => self.c_focus_card(p),
            Page::SelectableText => self.c_selectable(p, cx),
            _ => (p.tr("", ""), Vec::new()),
        };
        p.page(eyebrow, page.label(p.l), lead, blocks)
    }

    fn c_button(&mut self, p: &P) -> (&'static str, Vec<AnyElement>) {
        let t = &p.t;
        let variants = p
            .row(24.0)
            .child(p.cell(
                "primary",
                Button::primary("btn-p", t, p.tr("Guardar", "Save")).on_click(noop),
            ))
            .child(
                p.cell(
                    "tonal",
                    Button::tonal("btn-t", t, p.tr("Borrador", "Draft"))
                        .icon(Icon::Edit)
                        .on_click(noop),
                ),
            )
            .child(p.cell(
                "ghost",
                Button::ghost("btn-g", t, p.tr("Cancelar", "Cancel")).on_click(noop),
            ))
            .child(
                p.cell(
                    "primary + icon",
                    Button::primary("btn-pi", t, p.tr("Nuevo hilo", "New thread"))
                        .icon(Icon::Plus)
                        .on_click(noop),
                ),
            )
            .child(
                p.cell(
                    "GhostButton",
                    GhostButton::new("btn-gb", t, p.tr("Limpiar", "Clear"))
                        .icon(Icon::Close)
                        .on_click(noop),
                ),
            );
        let states = p
            .row(24.0)
            .child(p.cell(
                p.tr("Reposo", "Rest"),
                Button::tonal("btn-rest", t, "Button").on_click(noop),
            ))
            .child(p.cell(
                p.tr("Hover · pasa el cursor", "Hover · move the pointer"),
                Button::tonal("btn-hover", t, "Button").on_click(noop),
            ))
            .child(p.cell(
                p.tr("Foco de teclado", "Keyboard focus"),
                Button::tonal("btn-focus", t, "Button").on_click(noop),
            ))
            .child(p.cell(
                p.tr("Deshabilitado", "Disabled"),
                Button::tonal("btn-off", t, "Button").disabled(true),
            ))
            .child(
                p.cell(
                    p.tr("Con tooltip", "With tooltip"),
                    Button::tonal("btn-tip", t, "Button")
                        .tooltip("Ctrl+S")
                        .on_click(noop),
                ),
            )
            .child(
                p.cell(
                    "focusable(false)",
                    Button::tonal("btn-skip", t, "Button")
                        .focusable(false)
                        .on_click(noop),
                ),
            );
        (
            p.tr(
                "Botón de texto en tres pesos. Sin estado propio: quien lo usa guarda el valor y vuelve a pintar desde on_click. Cada botón es una parada de Tab con anillo de foco solo para teclado.",
                "Text button in three weights. Stateless: the caller keeps the value and re-renders from on_click. Every button is a Tab stop with a keyboard-only focus ring.",
            ),
            vec![
                p.example(p.tr("Variantes", "Variants"), None, variants, Some("button-variants")),
                p.example(
                    p.tr("Estados", "States"),
                    Some(p.tr(
                        "El anillo aparece solo tras usar el teclado (aquí está forzado). No hay estado de carga: pon un StatusGlyph o un Spinner al lado.",
                        "The ring only shows after keyboard use (forced here). There is no loading state: put a StatusGlyph or Spinner next to it.",
                    )),
                    states,
                    Some("button-states"),
                ),
            ],
        )
    }

    fn c_action(&mut self, p: &P) -> (&'static str, Vec<AnyElement>) {
        let t = &p.t;
        let c = t.colors;
        let sizes = p
            .row(24.0)
            .child(p.cell(
                "Md · Icon::Plus",
                Button::action("act-md", t, p.tr("Nueva reserva", "New booking")).on_click(noop),
            ))
            .child(
                p.cell(
                    "Lg · no_icon()",
                    Button::action("act-lg", t, "Commit")
                        .no_icon()
                        .size(ActionSize::Lg)
                        .on_click(noop),
                ),
            )
            .child(
                p.cell(
                    "icon(Icon::Send)",
                    Button::action("act-send", t, p.tr("Enviar", "Send"))
                        .icon(Icon::Send)
                        .on_click(noop),
                ),
            );
        let states = p
            .row(24.0)
            .child(p.cell(
                p.tr("Reposo · hover", "Rest · hover"),
                Button::action("act-rest", t, p.tr("Reservar", "Book")).on_click(noop),
            ))
            .child(p.cell(
                p.tr("Foco de teclado", "Keyboard focus"),
                Button::action("act-focus", t, p.tr("Reservar", "Book")).on_click(noop),
            ))
            .child(p.cell(
                p.tr("Deshabilitado", "Disabled"),
                Button::action("act-off", t, p.tr("Reservar", "Book")).disabled(true),
            ));
        let chip = |label: &'static str, fill: Rgba| {
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(div().size(px(16.0)).rounded_full().bg(fill))
                .child(p.caption(label))
        };
        let tones = p
            .row(20.0)
            .child(chip("accent_strong", c.accent_strong))
            .child(chip("accent_strong_hover", c.accent_strong_hover))
            .child(chip("accent_strong_press", c.accent_strong_press))
            .child(chip("accent", c.accent));
        (
            p.tr(
                "La píldora de llamada a la acción en accent_strong (#005EEB), con degradado y sombra. Como máximo una por vista; su azul nunca se usa como color de texto sobre oscuro.",
                "The call-to-action pill in accent_strong (#005EEB), with gradient and shadow. At most one per view; its blue is never a text color on dark.",
            ),
            vec![
                p.example(p.tr("Tamaños e icono", "Sizes and icon"), None, sizes, Some("action-button")),
                p.example(p.tr("Estados", "States"), None, states, None),
                p.example(
                    p.tr("Tonos", "Tones"),
                    Some(p.tr(
                        "Con un acento propio, Theme::with_accent deriva estos tonos con contraste ≥ 4,5:1 sobre el texto blanco.",
                        "With a custom accent, Theme::with_accent derives these tones with ≥ 4.5:1 contrast against white text.",
                    )),
                    tones,
                    None,
                ),
            ],
        )
    }

    fn c_pill(&mut self, p: &P) -> (&'static str, Vec<AnyElement>) {
        let t = &p.t;
        let d = &self.demo;
        let tab_items = [
            (Icon::Terminal, "crates"),
            (Icon::Agents, "agent"),
            (Icon::Files, "docs"),
        ];
        let tabs = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(4.0))
            .children(tab_items.into_iter().enumerate().map(|(ix, (ic, label))| {
                Pill::new(format!("pill-tab-{ix}"), t)
                    .icon(ic)
                    .label(label)
                    .active(d.tab == ix)
                    .on_click(click(&p.this, move |d| d.tab = ix))
            }))
            .child(
                IconButton::new("pill-add", t, Icon::Plus)
                    .size(28.0)
                    .emphasize_on_hover(true),
            );
        // Compact pills live on a status bar (bg): paint one so their surface_1 reads.
        let chips = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(8.0))
            .px(px(8.0))
            .py(px(6.0))
            .rounded(px(10.0))
            .bg(t.colors.bg)
            .child(
                Pill::compact("pill-branch", t)
                    .icon(Icon::GitBranch)
                    .label("main")
                    .tooltip(p.tr("Rama main · limpia", "Branch main · clean")),
            )
            .child(
                Pill::compact("pill-tokens", t)
                    .label("Tokens 12.4M")
                    .child(DitherMeter::new(t).value(Some(0.42)))
                    .tooltip(p.tr("Facturable: 12.4M\nestimado", "Billable: 12.4M\nestimated")),
            )
            .child(Pill::compact("pill-ram", t).label("RAM 76 MB"));
        let states = p
            .row(24.0)
            .child(
                p.cell(
                    p.tr("Reposo", "Rest"),
                    Pill::new("pill-rest", t)
                        .icon(Icon::Files)
                        .label("docs")
                        .on_click(noop),
                ),
            )
            .child(
                p.cell(
                    p.tr("Activa", "Active"),
                    Pill::new("pill-on", t)
                        .icon(Icon::Files)
                        .label("docs")
                        .active(true)
                        .on_click(noop),
                ),
            )
            .child(
                p.cell(
                    p.tr("Foco de teclado", "Keyboard focus"),
                    Pill::new("pill-focus", t)
                        .icon(Icon::Files)
                        .label("docs")
                        .on_click(noop),
                ),
            )
            .child(p.cell(
                p.tr("Sin clic (etiqueta)", "No click (label)"),
                Pill::new("pill-static", t).label("v0.1.0"),
            ));
        let nav_items = [
            (Icon::Terminal, p.tr("Terminal", "Terminal")),
            (Icon::GitBranch, "Git"),
            (
                Icon::Files,
                p.tr(
                    "Archivos con un nombre muy, muy largo que se corta",
                    "Files with a very, very long name that gets cut",
                ),
            ),
        ];
        let nav = div()
            .w(px(260.0))
            .p(px(6.0))
            .rounded(px(14.0))
            .bg(t.colors.bg)
            .flex()
            .flex_col()
            .gap(px(2.0))
            .children(nav_items.into_iter().enumerate().map(|(ix, (ic, label))| {
                Pill::new(format!("pill-nav-{ix}"), t)
                    .full_width(true)
                    .icon(ic)
                    .label(label)
                    .active(d.nav == ix)
                    .on_click(click(&p.this, move |d| d.nav = ix))
            }));
        (
            p.tr(
                "La píldora es pestaña, chip de barra de estado y fila de navegación. El estado activo es una píldora gris (surface_3), nunca una línea de color.",
                "The pill is a tab, a status-bar chip and a navigation row. The active state is a grey pill (surface_3), never a colored line.",
            ),
            vec![
                p.example(
                    p.tr("Pestañas y chips", "Tabs and chips"),
                    Some(p.tr("Pill::new es de 28 px; Pill::compact de 20 px, con fondo surface_1 y cualquier hijo (aquí un DitherMeter).", "Pill::new is 28 px; Pill::compact is 20 px, on surface_1 and with any child (a DitherMeter here).")),
                    div().flex().flex_col().items_start().gap(px(16.0)).child(tabs).child(chips),
                    Some("pill-tabs"),
                ),
                p.example(p.tr("Estados", "States"), None, states, None),
                p.example(
                    p.tr("Lista de navegación", "Navigation list"),
                    Some(p.tr("full_width(true) ocupa la fila y corta la etiqueta con elipsis.", "full_width(true) fills the row and ellipsizes the label.")),
                    nav,
                    Some("pill-nav"),
                ),
            ],
        )
    }

    fn c_icon_button(&mut self, p: &P) -> (&'static str, Vec<AnyElement>) {
        let t = &p.t;
        let icons = [
            Icon::Terminal,
            Icon::Files,
            Icon::GitBranch,
            Icon::Agents,
            Icon::History,
            Icon::Settings,
        ];
        let tips = [
            "Terminal",
            "Archivos",
            "Git",
            "Agentes",
            "Historial",
            "Ajustes",
        ];
        let tips_en = ["Terminal", "Files", "Git", "Agents", "History", "Settings"];
        let rail = div()
            .flex()
            .flex_row()
            .gap(px(4.0))
            .p(px(6.0))
            .rounded(px(14.0))
            .bg(t.colors.bg)
            .children(icons.into_iter().enumerate().map(|(ix, ic)| {
                IconButton::new(format!("ib-rail-{ix}"), t, ic)
                    .active(self.demo.rail == ix)
                    .tooltip(p.l.t(tips[ix], tips_en[ix]))
                    .on_click(click(&p.this, move |d| d.rail = ix))
            }));
        let variants = p
            .row(24.0)
            .child(p.cell(
                p.tr("Reposo", "Rest"),
                IconButton::new("ib-rest", t, Icon::Search).on_click(noop),
            ))
            .child(
                p.cell(
                    p.tr("Activo", "Active"),
                    IconButton::new("ib-on", t, Icon::Search)
                        .active(true)
                        .on_click(noop),
                ),
            )
            .child(p.cell(
                p.tr("Foco de teclado", "Keyboard focus"),
                IconButton::new("ib-focus", t, Icon::Search).on_click(noop),
            ))
            .child(
                p.cell(
                    "size(28) · emphasize",
                    IconButton::new("ib-add", t, Icon::Plus)
                        .size(28.0)
                        .emphasize_on_hover(true)
                        .on_click(noop),
                ),
            )
            .child(
                p.cell(
                    "glass(true)",
                    IconButton::new("ib-glass", t, Icon::Layout)
                        .glass(true)
                        .on_click(noop),
                ),
            );
        let rot = p.row(8.0).children(
            [
                ("ib-r0", Icon::ChevronDown, Rotation::None, "None"),
                ("ib-r1", Icon::ChevronDown, Rotation::Deg180, "Deg180"),
                ("ib-r2", Icon::ChevronRight, Rotation::None, "None"),
                ("ib-r3", Icon::ChevronRight, Rotation::Deg180, "Deg180"),
            ]
            .into_iter()
            .map(|(id, ic, r, label)| {
                p.cell(label, IconButton::new(id, t, ic).rotate(r).on_click(noop))
            }),
        );
        (
            p.tr(
                "Botón cuadrado de icono para rieles y barras de herramientas: 32 px, píldora gris cuando está activo y tooltip opcional.",
                "Square icon button for rails and toolbars: 32 px, grey pill when active and an optional tooltip.",
            ),
            vec![
                p.example(p.tr("Riel", "Rail"), Some(p.tr("Haz clic para mover el activo.", "Click to move the active one.")), div().flex().child(rail), Some("icon-button")),
                p.example(p.tr("Variantes y estados", "Variants and states"), None, variants, None),
                p.example(
                    p.tr("Rotación", "Rotation"),
                    Some(p.tr("Los chevrons hacia arriba e izquierda se derivan rotando en código, sin SVG extra.", "Up and left chevrons are derived by rotating in code, no extra SVG.")),
                    rot,
                    None,
                ),
            ],
        )
    }

    fn c_segmented(&mut self, p: &P) -> (&'static str, Vec<AnyElement>) {
        let t = &p.t;
        let d = &self.demo;
        let basic = SegmentedControl::new(
            "seg-basic",
            t,
            [
                p.tr("Sistema", "System"),
                p.tr("Oscuro", "Dark"),
                p.tr("Claro", "Light"),
            ],
        )
        .track(t.colors.surface_2)
        .selected(d.seg)
        .on_change(upd(&p.this, |d, ix| d.seg = ix));
        let icons = SegmentedControl::new(
            "seg-icons",
            t,
            [
                Segment::new(p.tr("Lista", "List")).icon(Icon::Files),
                Segment::new(p.tr("Mapa", "Map")).icon(Icon::Map),
                Segment::new(p.tr("Historial", "History")).icon(Icon::History),
            ],
        )
        .compact(true)
        .track(t.colors.surface_2)
        .selected(d.seg_view)
        .on_change(upd(&p.this, |d, ix| d.seg_view = ix));
        let states = p
            .row(24.0)
            .child(
                p.cell(
                    p.tr("Reposo", "Rest"),
                    SegmentedControl::new("seg-rest", t, ["A", "B", "C"])
                        .track(t.colors.surface_2)
                        .selected(0)
                        .on_change(|_, _, _| {}),
                ),
            )
            .child(
                p.cell(
                    p.tr("Foco de teclado (segmento 2)", "Keyboard focus (segment 2)"),
                    SegmentedControl::new("seg-focus", t, ["A", "B", "C"])
                        .track(t.colors.surface_2)
                        .selected(0)
                        .on_change(|_, _, _| {}),
                ),
            )
            .child(
                p.cell(
                    "compact(true)",
                    SegmentedControl::new("seg-compact", t, ["A", "B", "C"])
                        .track(t.colors.surface_2)
                        .compact(true)
                        .selected(2)
                        .on_change(|_, _, _| {}),
                ),
            );
        (
            p.tr(
                "Elección exclusiva entre pocas opciones. El segmento elegido es una píldora sobre la pista; las flechas mueven la selección.",
                "Exclusive choice between a few options. The chosen segment is a pill on the track; arrow keys move the selection.",
            ),
            vec![
                p.example(p.tr("Básico", "Basic"), None, div().flex().child(basic), Some("segmented")),
                p.example(p.tr("Con iconos, compacto", "With icons, compact"), None, div().flex().child(icons), Some("segmented-icons")),
                p.example(p.tr("Estados", "States"), None, states, None),
            ],
        )
    }

    fn c_toggle(&mut self, p: &P) -> (&'static str, Vec<AnyElement>) {
        let t = &p.t;
        let d = &self.demo;
        let states = p
            .row(32.0)
            .child(p.cell(
                p.tr("Apagado", "Off"),
                Toggle::new("tg-off", t).on(false).on_change(|_, _, _| {}),
            ))
            .child(p.cell(
                p.tr("Encendido", "On"),
                Toggle::new("tg-on", t).on(true).on_change(|_, _, _| {}),
            ))
            .child(p.cell(
                p.tr("Foco de teclado", "Keyboard focus"),
                Toggle::new("tg-focus", t).on(true).on_change(|_, _, _| {}),
            ));
        let labels = [
            (
                p.tr("Migas en la barra de título", "Breadcrumb in the titlebar"),
                p.tr(
                    "Muestra la ruta del proyecto activo.",
                    "Shows the path of the active project.",
                ),
            ),
            (
                p.tr("Reducir movimiento", "Reduce motion"),
                p.tr(
                    "Quita las animaciones de hover y pulsación.",
                    "Removes hover and press animations.",
                ),
            ),
            (
                p.tr("Sonido al terminar", "Sound when done"),
                p.tr(
                    "Un aviso corto cuando un agente acaba.",
                    "A short chime when an agent finishes.",
                ),
            ),
        ];
        let rows = div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .max_w(px(560.0))
            .children(labels.into_iter().enumerate().map(|(ix, (label, desc))| {
                SettingRow::new(
                    t,
                    label,
                    Toggle::new(format!("tg-row-{ix}"), t)
                        .on(d.toggles[ix])
                        .on_change(upd(&p.this, move |d, on| d.toggles[ix] = on)),
                )
                .description(desc)
            }));
        (
            p.tr(
                "Interruptor de encendido / apagado que aplica el cambio al instante. Espacio o Enter lo conmutan con el teclado.",
                "On / off switch that applies the change at once. Space or Enter toggle it from the keyboard.",
            ),
            vec![
                p.example(p.tr("Estados", "States"), None, states, Some("toggle")),
                p.example(p.tr("En filas de ajustes", "In setting rows"), None, rows, None),
            ],
        )
    }

    fn c_slider(&mut self, p: &P) -> (&'static str, Vec<AnyElement>) {
        let t = &p.t;
        let d = &self.demo;
        let value_label = |v: f32| {
            div()
                .w(px(48.0))
                .text_size(px(12.0))
                .text_color(t.colors.muted)
                .child(format!("{v:.0} %"))
        };
        let live = div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(12.0))
                    .child(
                        Slider::new("sl-volume", t)
                            .range(0.0, 100.0)
                            .value(d.volume)
                            .default_value(60.0)
                            .step(1.0)
                            .width(260.0)
                            .on_change(upd(&p.this, |d, v| d.volume = v)),
                    )
                    .child(value_label(d.volume)),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(12.0))
                    .child(
                        Slider::new("sl-opacity", t)
                            .range(0.0, 100.0)
                            .value(d.opacity)
                            .step(10.0)
                            .width(260.0)
                            .on_change(upd(&p.this, |d, v| d.opacity = v)),
                    )
                    .child(value_label(d.opacity)),
            );
        let states = p
            .row(32.0)
            .child(
                p.cell(
                    p.tr("Reposo", "Rest"),
                    Slider::new("sl-rest", t)
                        .value(0.3)
                        .width(160.0)
                        .on_change(|_, _, _| {}),
                ),
            )
            .child(
                p.cell(
                    p.tr("Foco de teclado", "Keyboard focus"),
                    Slider::new("sl-focus", t)
                        .value(0.6)
                        .width(160.0)
                        .on_change(|_, _, _| {}),
                ),
            );
        (
            p.tr(
                "Valor continuo o por pasos. La marca de default_value se recupera con doble clic; flechas, RePág / AvPág, Inicio y Fin desde el teclado.",
                "Continuous or stepped value. The default_value tick is restored with a double click; arrows, PageUp / PageDown, Home and End from the keyboard.",
            ),
            vec![
                p.example(
                    p.tr("En vivo", "Live"),
                    Some(p.tr("El primero tiene default_value(60) y paso 1; el segundo, paso 10.", "The first has default_value(60) and step 1; the second, step 10.")),
                    live,
                    Some("slider"),
                ),
                p.example(p.tr("Estados", "States"), None, states, None),
            ],
        )
    }

    fn c_swatch(&mut self, p: &P) -> (&'static str, Vec<AnyElement>) {
        let t = &p.t;
        let accents = crate::app::ACCENTS.map(rgb);
        let live = SwatchRow::new("sw-live", t, accents)
            .selected(Some(self.demo.swatch))
            .on_select(upd(&p.this, |d, ix| d.swatch = ix));
        let edge = SwatchRow::new(
            "sw-edge",
            t,
            [0xFFFFFF, 0xF4F4F6, 0x1B1B1F, 0x000000, 0x00AAFF].map(rgb),
        );
        let states = p
            .row(32.0)
            .child(p.cell(
                p.tr("Sin selección", "No selection"),
                SwatchRow::new("sw-none", t, accents[..3].to_vec()),
            ))
            .child(
                p.cell(
                    p.tr("Foco de teclado (2.º)", "Keyboard focus (2nd)"),
                    SwatchRow::new("sw-focus", t, accents[..3].to_vec())
                        .selected(Some(0))
                        .on_select(|_, _, _| {}),
                ),
            );
        (
            p.tr(
                "Fila de muestras redondas para elegir un acento. La elegida lleva un anillo del color del texto.",
                "Row of round swatches to pick an accent. The chosen one gets a text-colored ring.",
            ),
            vec![
                p.example(p.tr("Acentos", "Accents"), None, live, Some("swatch")),
                p.example(
                    p.tr("Contraste con la superficie", "Contrast with the surface"),
                    Some(p.tr("Una muestra que se funde con el fondo (< 1,5:1) recibe un anillo outline_soft, en cualquier modo.", "A swatch that melts into the background (< 1.5:1) gets an outline_soft ring, in every mode.")),
                    edge,
                    None,
                ),
                p.example(p.tr("Estados", "States"), None, states, None),
            ],
        )
    }

    fn c_checkbox(&mut self, p: &P) -> (&'static str, Vec<AnyElement>) {
        let t = &p.t;
        let c = t.colors;
        let d = &self.demo;
        let checks = p
            .row(32.0)
            .child(
                p.cell(
                    p.tr("Marcada", "Checked"),
                    Checkbox::new("ck-a", t)
                        .label(p.tr("Enviar diagnósticos", "Send diagnostics"))
                        .checked(d.checks[0])
                        .on_change(upd(&p.this, |d, v| d.checks[0] = v)),
                ),
            )
            .child(
                p.cell(
                    p.tr("Sin marcar", "Unchecked"),
                    Checkbox::new("ck-b", t)
                        .label(p.tr("Recordar sesión", "Remember session"))
                        .checked(d.checks[1])
                        .on_change(upd(&p.this, |d, v| d.checks[1] = v)),
                ),
            )
            .child(
                p.cell(
                    p.tr("Foco de teclado", "Keyboard focus"),
                    Checkbox::new("ck-focus", t)
                        .label("Focus")
                        .checked(true)
                        .on_change(|_, _, _| {}),
                ),
            )
            .child(
                p.cell(
                    p.tr("Deshabilitada", "Disabled"),
                    Checkbox::new("ck-off", t)
                        .label(p.tr("Bloqueada", "Locked"))
                        .checked(true)
                        .disabled(true),
                ),
            );
        let opts = [
            p.tr("Compacta", "Compact"),
            p.tr("Cómoda", "Comfortable"),
            p.tr("Amplia", "Spacious"),
        ];
        let radios = p
            .row(40.0)
            .child(
                p.cell(
                    "horizontal(true)",
                    RadioGroup::new("rg-h", t, opts)
                        .selected(Some(d.density))
                        .horizontal(true)
                        .on_change(upd(&p.this, |d, ix| d.density = ix)),
                ),
            )
            .child(
                p.cell(
                    p.tr("Vertical", "Vertical"),
                    RadioGroup::new("rg-v", t, opts)
                        .selected(Some(d.density))
                        .on_change(upd(&p.this, |d, ix| d.density = ix)),
                ),
            )
            .child(
                p.cell(
                    p.tr("Foco (2.ª opción)", "Focus (2nd option)"),
                    RadioGroup::new("rg-focus", t, opts)
                        .selected(Some(0))
                        .on_change(|_, _, _| {}),
                ),
            )
            .child(
                p.cell(
                    p.tr("Deshabilitado", "Disabled"),
                    RadioGroup::new("rg-off", t, opts)
                        .selected(Some(2))
                        .disabled(true),
                ),
            );
        let models = [
            (
                p.tr("Rápido", "Fast"),
                p.tr(
                    "Modelo pequeño, respuestas cortas",
                    "Small model, short answers",
                ),
            ),
            (
                p.tr("Equilibrado", "Balanced"),
                p.tr("El de siempre", "The default"),
            ),
            (
                p.tr("Profundo", "Deep"),
                p.tr(
                    "Más razonamiento, más tokens",
                    "More reasoning, more tokens",
                ),
            ),
        ];
        let rows = div()
            .max_w(px(420.0))
            .flex()
            .flex_col()
            .gap(px(4.0))
            .children(models.into_iter().enumerate().map(|(ix, (title, sub))| {
                RadioRow::new("rr-model", ix, 3, t)
                    .selected(Some(d.radio_row))
                    .on_select(upd(&p.this, |d, i| d.radio_row = i))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(title)
                            .child(div().text_size(px(12.0)).text_color(c.muted).child(sub)),
                    )
            }));
        (
            p.tr(
                "Casilla para opciones independientes; RadioGroup y RadioRow para una elección exclusiva. RadioRow es una sola parada de Tab: flechas para moverse, Espacio para elegir.",
                "Checkbox for independent options; RadioGroup and RadioRow for an exclusive choice. RadioRow is a single Tab stop: arrows to move, Space to pick.",
            ),
            vec![
                p.example("Checkbox", None, checks, Some("checkbox")),
                p.example("RadioGroup", None, radios, Some("radio-group")),
                p.example("RadioRow", Some(p.tr("Filas grandes con cualquier contenido.", "Large rows with any content.")), rows, Some("radio-row")),
            ],
        )
    }

    fn c_select(&mut self, p: &P, cx: &mut Context<Self>) -> (&'static str, Vec<AnyElement>) {
        let d = &self.demo;
        let open = d.select.read(cx).is_open();
        let basic = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_start()
            .gap(px(20.0))
            .pb(px(if open { 136.0 } else { 0.0 }))
            .child(d.select.clone())
            .child(div().pt(px(10.0)).child(p.caption(p.tr(
                "Clic, Enter o Espacio para abrir.",
                "Click, Enter or Space to open.",
            ))));
        let states = p
            .row(24.0)
            .child(p.cell("placeholder", d.select_empty.clone()))
            .child(p.cell(
                p.tr("Foco de teclado", "Keyboard focus"),
                d.select_focus.clone(),
            ))
            .child(p.cell(p.tr("Deshabilitado", "Disabled"), d.select_disabled.clone()));
        let long = div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(d.select_long.clone())
            .child(p.caption(p.tr(
                "120 opciones: por encima de 50 la lista se virtualiza. max_w(300) corta la etiqueta con elipsis.",
                "120 options: above 50 the list is virtualized. max_w(300) ellipsizes the label.",
            )));
        (
            p.tr(
                "Desplegable de una opción. Es una entidad (guarda abierto / cerrado y el resaltado); emite SelectEvent al cambiar. Flechas, Enter, Esc y escribir para saltar.",
                "Single-choice dropdown. It is an entity (it keeps open / closed and the highlight); it emits SelectEvent on change. Arrows, Enter, Esc and type-ahead.",
            ),
            vec![
                p.example(
                    p.tr("Con valor", "With a value"),
                    Some(p.tr("Las opciones pueden llevar detalle (recomendado) o estar deshabilitadas (OLED).", "Options may carry a detail (recommended) or be disabled (OLED).")),
                    basic,
                    Some("select"),
                ),
                p.example(p.tr("Estados", "States"), None, states, None),
                p.example(p.tr("Lista larga", "Long list"), None, long, None),
            ],
        )
    }

    fn c_text_field(&mut self, p: &P) -> (&'static str, Vec<AnyElement>) {
        let d = &self.demo;
        let w = 320.0_f32.min(p.width - 48.0);
        let field = |label: &'static str, f: &Entity<mk_ui::TextField>| {
            div()
                .w(px(w))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(f.clone())
                .child(p.caption(label))
        };
        let basics = p
            .row(24.0)
            .child(field(p.tr("Con valor", "With a value"), &d.tf_name))
            .child(field(
                p.tr(
                    "Placeholder · bórralo todo: error en vivo",
                    "Placeholder · clear it: live error",
                ),
                &d.tf_empty,
            ))
            .child(field(
                p.tr("set_error(Some(..))", "set_error(Some(..))"),
                &d.tf_error,
            ))
            .child(field(
                p.tr(
                    "set_invalid(true) · solo borde",
                    "set_invalid(true) · border only",
                ),
                &d.tf_invalid,
            ));
        let variants = p
            .row(24.0)
            .child(field(
                p.tr("monospace(true) · elipsis", "monospace(true) · ellipsis"),
                &d.tf_mono,
            ))
            .child(field("password(true)", &d.tf_secret))
            .child(field("read_only(true)", &d.tf_frozen))
            .child(field("TextArea::area · lines(2, 5)", &d.ta_notes));
        (
            p.tr(
                "El único campo de texto del kit: IME, portapapeles, selección, deshacer y elipsis al perder el foco. TextArea es el mismo tipo en multilínea. Emite TextFieldEvent (Changed, Submit, Cancel, Blur).",
                "The kit's only text input: IME, clipboard, selection, undo and an ellipsis when it loses focus. TextArea is the same type, multi-line. It emits TextFieldEvent (Changed, Submit, Cancel, Blur).",
            ),
            vec![
                p.example(p.tr("Estados", "States"), None, basics, Some("text-field")),
                p.example(p.tr("Variantes", "Variants"), None, variants, Some("text-field-variants")),
            ],
        )
    }

    fn c_tooltip(&mut self, p: &P) -> (&'static str, Vec<AnyElement>) {
        let t = &p.t;
        let live = p
            .row(16.0)
            .child(
                IconButton::new("tt-info", t, Icon::Info)
                    .tooltip(p.tr("Información", "Information"))
                    .on_click(noop),
            )
            .child(
                Button::tonal("tt-btn", t, p.tr("Guardar", "Save"))
                    .tooltip("Ctrl+S")
                    .on_click(noop),
            )
            .child(
                Pill::compact("tt-pill", t)
                    .label("Tokens 12.4M")
                    .tooltip(p.tr(
                        "Facturable: 12.4M\nEntrada 1.2M · Salida 2.1M\nestimado",
                        "Billable: 12.4M\nInput 1.2M · Output 2.1M\nestimated",
                    )),
            );
        let bubbles = p
            .row(16.0)
            .child(Tooltip::bubble(t, p.tr("Copiar código", "Copy code")))
            .child(Tooltip::bubble(
                t,
                p.tr(
                    "Facturable: 12.4M\nCaché (lecturas): 84M\nestimado",
                    "Billable: 12.4M\nCache (reads): 84M\nestimated",
                ),
            ));
        (
            p.tr(
                "Burbuja de ayuda al pasar el cursor. Todos los componentes con .tooltip(..) usan esta misma vista; para un div propio, Tooltip::text.",
                "Help bubble on hover. Every component with .tooltip(..) uses this same view; for your own div, Tooltip::text.",
            ),
            vec![
                p.example(p.tr("Pasa el cursor", "Hover these"), None, live, Some("tooltip")),
                p.example(
                    p.tr("La burbuja", "The bubble"),
                    Some(p.tr("Tooltip::bubble la pinta sin hover, para documentación. Admite varias líneas.", "Tooltip::bubble paints it without hover, for docs. Multi-line is fine.")),
                    bubbles,
                    None,
                ),
            ],
        )
    }

    fn c_popover(&mut self, p: &P) -> (&'static str, Vec<AnyElement>) {
        let t = &p.t;
        let d = &self.demo;
        let presets = [
            p.tr("Compacta", "Compact"),
            p.tr("Cómoda", "Comfortable"),
            p.tr("Amplia", "Spacious"),
        ];
        let start = Popover::new("pop-start", t)
            .open(d.popover_open)
            .placement(Placement::BottomStart)
            .width(220.0)
            .on_dismiss({
                let this = p.this.clone();
                move |_, cx| {
                    this.update(cx, |g, cx| {
                        g.demo.popover_open = false;
                        cx.notify();
                    })
                }
            })
            .trigger(
                Pill::new("pop-start-trigger", t)
                    .icon(Icon::Layout)
                    .label(p.tr("Disposición", "Layout"))
                    .active(d.popover_open)
                    .on_click(click(&p.this, |d| {
                        d.popover_open = !d.popover_open;
                        d.popover_end_open = false;
                    })),
            )
            .child(SectionLabel::new(t, "Presets"))
            .children(presets.into_iter().enumerate().map(|(i, label)| {
                ListRow::new(("pop-row", i), t)
                    .icon(Icon::Layout)
                    .title(label)
                    .selected(i == 1)
                    .on_click(click(&p.this, |d| d.popover_open = false))
            }));
        let end = Popover::new("pop-end", t)
            .open(d.popover_end_open)
            .placement(Placement::BottomEnd)
            .width(240.0)
            .on_dismiss({
                let this = p.this.clone();
                move |_, cx| {
                    this.update(cx, |g, cx| {
                        g.demo.popover_end_open = false;
                        cx.notify();
                    })
                }
            })
            .trigger(
                IconButton::new("pop-end-trigger", t, Icon::Dots)
                    .active(d.popover_end_open)
                    .tooltip(p.tr("Más", "More"))
                    .on_click(click(&p.this, |d| {
                        d.popover_end_open = !d.popover_end_open;
                        d.popover_open = false;
                    })),
            )
            .child(
                ListRow::new("pop-e0", t)
                    .icon(Icon::Copy)
                    .title(p.tr("Duplicar", "Duplicate"))
                    .on_click(noop),
            )
            .child(
                ListRow::new("pop-e1", t)
                    .icon(Icon::Archive)
                    .title(p.tr("Archivar", "Archive"))
                    .on_click(noop),
            )
            .child(
                ListRow::new("pop-e2", t)
                    .icon(Icon::Trash)
                    .title(p.tr("Eliminar", "Delete"))
                    .on_click(noop),
            );
        let stage = div()
            .h(px(220.0))
            .flex()
            .flex_row()
            .items_start()
            .justify_between()
            .child(start)
            .child(end);
        (
            p.tr(
                "Superficie flotante anclada a un disparador: el único sitio con borde (outline_soft de 1 px). Se cierra con Esc o con un clic fuera; en ventanas de menos de 720 px puede abrirse como hoja.",
                "Floating surface anchored to a trigger: the only place with a border (1 px outline_soft). Esc or a click outside closes it; under 720 px windows it can open as a sheet.",
            ),
            vec![p.example(
                p.tr("BottomStart y BottomEnd", "BottomStart and BottomEnd"),
                Some(p.tr("Haz clic en los disparadores.", "Click the triggers.")),
                stage,
                Some("popover"),
            )],
        )
    }

    fn c_list(&mut self, p: &P) -> (&'static str, Vec<AnyElement>) {
        let t = &p.t;
        let l = p.l;
        let sel = self.demo.row_sel;
        let card_w = 420.0_f32.min(p.width - 48.0);
        let rows = div()
            .w(px(card_w))
            .p(px(6.0))
            .rounded(px(14.0))
            .bg(t.colors.bg)
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(
                ListRow::new("lr-0", t)
                    .title(l.t(ROWS[0].0, ROWS[0].1))
                    .subtitle(ROWS[0].2)
                    .meta(ROWS[0].3)
                    .status(RowStatus::Done)
                    .selected(true)
                    .on_click(noop),
            )
            .child(
                ListRow::new("lr-1", t)
                    .title(l.t(ROWS[1].0, ROWS[1].1))
                    .subtitle(ROWS[1].2)
                    .meta(ROWS[1].3)
                    .status(RowStatus::Waiting)
                    .on_click(noop),
            )
            .child(
                ListRow::new("lr-2", t)
                    .icon(Icon::Folder)
                    .title("crates/mk_ui")
                    .meta("24")
                    .on_click(noop),
            )
            .child(
                ListRow::new("lr-3", t)
                    .icon(Icon::Settings)
                    .title(l.t("Solo título", "Title only"))
                    .on_click(noop),
            );
        let this = p.this.clone();
        let theme = *t;
        let list = VirtualList::new("lr-virtual", 10_000, ListRow::HEIGHT, move |range, _, _| {
            range
                .map(|ix| {
                    let (es, en, sub, meta, st) = ROWS[ix % ROWS.len()];
                    let st = if st == RowStatus::Working {
                        RowStatus::Waiting
                    } else {
                        st
                    };
                    ListRow::new(("lr-row", ix), &theme)
                        .title(format!("{} · {}", l.t(es, en), ix + 1))
                        .subtitle(sub)
                        .meta(meta)
                        .status(st)
                        .selected(ix == sel)
                        .on_click(click(&this, move |d| d.row_sel = ix))
                        .into_any_element()
                })
                .collect()
        })
        .track_scroll(self.demo.list_scroll.clone())
        .h(px(ListRow::HEIGHT * 6.0));
        let virt = div()
            .w(px(card_w))
            .p(px(6.0))
            .rounded(px(14.0))
            .bg(t.colors.bg)
            .child(list);
        (
            p.tr(
                "ListRow es la fila de 44 px de listas, menús y paneles (título, subtítulo, metadato, estado). VirtualList pinta solo las filas visibles de listas de cualquier tamaño.",
                "ListRow is the 44 px row of lists, menus and panels (title, subtitle, meta, status). VirtualList only paints the visible rows of lists of any size.",
            ),
            vec![
                p.example("ListRow", None, rows, Some("list-row")),
                p.example(
                    p.tr("VirtualList · 10 000 filas", "VirtualList · 10,000 rows"),
                    Some(p.tr("Desplázate y elige una fila: solo existen las que se ven.", "Scroll and pick a row: only the visible ones exist.")),
                    virt,
                    Some("virtual-list"),
                ),
            ],
        )
    }

    fn c_setting_row(&mut self, p: &P) -> (&'static str, Vec<AnyElement>) {
        let t = &p.t;
        let d = &self.demo;
        let narrow = p.width < 560.0;
        let card = Card::new(t)
            .tone(CardTone::High, t)
            .p(px(8.0))
            .max_w(px(640.0))
            .flex()
            .flex_col()
            .child(
                SettingRow::new(
                    t,
                    p.tr("Hook de estado", "Status hook"),
                    Toggle::new("sr-hook", t)
                        .on(d.toggles[0])
                        .on_change(upd(&p.this, |d, on| d.toggles[0] = on)),
                )
                .description(p.tr(
                    "Avisa al terminal cuando un agente termina.",
                    "Tells the terminal when an agent finishes.",
                ))
                .padded(true)
                .stacked(narrow),
            )
            .child(
                SettingRow::new(
                    t,
                    p.tr("Densidad", "Density"),
                    SegmentedControl::new(
                        "sr-density",
                        t,
                        [p.tr("Compacta", "Compact"), p.tr("Cómoda", "Comfortable")],
                    )
                    .compact(true)
                    .selected(d.density.min(1))
                    .on_change(upd(&p.this, |d, ix| d.density = ix)),
                )
                .padded(true)
                .stacked(narrow),
            )
            .child(
                SettingRow::new(
                    t,
                    p.tr("Translucidez de la barra lateral", "Sidebar translucency"),
                    Slider::new("sr-alpha", t)
                        .range(0.0, 100.0)
                        .value(d.opacity)
                        .step(1.0)
                        .width(160.0)
                        .on_change(upd(&p.this, |d, v| d.opacity = v)),
                )
                .description(format!("{:.0} %", d.opacity))
                .padded(true)
                .stacked(narrow),
            )
            .child(
                SettingRow::new(
                    t,
                    p.tr("Ruta del shell", "Shell path"),
                    Button::tonal("sr-browse", t, p.tr("Examinar", "Browse")).on_click(noop),
                )
                .description("C:\\Program Files\\PowerShell\\7\\pwsh.exe")
                .error(Some(
                    p.tr("El archivo no existe.", "The file does not exist.")
                        .into(),
                ))
                .padded(true)
                .stacked(narrow),
            );
        let stacked = Card::new(t)
            .tone(CardTone::High, t)
            .p(px(8.0))
            .max_w(px(420.0))
            .child(
                SettingRow::new(
                    t,
                    p.tr("Acento", "Accent"),
                    SwatchRow::new("sr-sw", t, crate::app::ACCENTS.map(rgb))
                        .selected(Some(d.swatch))
                        .on_select(upd(&p.this, |d, ix| d.swatch = ix)),
                )
                .description(p.tr(
                    "stacked(true): el control va debajo.",
                    "stacked(true): the control goes below.",
                ))
                .padded(true)
                .stacked(true),
            );
        (
            p.tr(
                "La fila de ajustes: etiqueta, descripción y error a la izquierda; el control a la derecha, o debajo con stacked(true) cuando no cabe. El texto nunca baja de 120 px de ancho.",
                "The settings row: label, description and error on the left; the control on the right, or below with stacked(true) when it does not fit. The text never drops under 120 px.",
            ),
            vec![
                p.example(p.tr("Lado a lado", "Side by side"), None, card, Some("setting-row")),
                p.example(p.tr("Apilada", "Stacked"), None, stacked, None),
            ],
        )
    }

    fn c_card(&mut self, p: &P) -> (&'static str, Vec<AnyElement>) {
        let t = &p.t;
        let c = t.colors;
        let tones = p.row(12.0).p(px(12.0)).rounded(px(14.0)).bg(c.bg).children(
            [
                ("Base · surface_0", CardTone::Base),
                ("Raised · surface_1", CardTone::Raised),
                ("High · surface_2", CardTone::High),
            ]
            .into_iter()
            .map(|(label, tone)| {
                Card::new(t)
                    .tone(tone, t)
                    .w(px(180.0))
                    .h(px(84.0))
                    .p(px(14.0))
                    .flex()
                    .flex_col()
                    .justify_end()
                    .text_size(px(12.0))
                    .text_color(c.muted)
                    .child(label)
            }),
        );
        let nested = Card::new(t)
            .tone(CardTone::Base, t)
            .p(px(16.0))
            .max_w(px(520.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(SectionLabel::new(t, p.tr("Apariencia", "Appearance")))
            .child(
                Card::new(t)
                    .tone(CardTone::High, t)
                    .p(px(14.0))
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .child(p.tr("Tarjeta dentro de tarjeta", "Card inside a card")),
                    )
                    .child(p.caption(p.tr(
                        "Cada nivel sube un tono. Sin bordes ni líneas.",
                        "Each level goes up one tone. No borders, no lines.",
                    ))),
            )
            .child(
                SectionLabel::new(t, p.tr("Sección en mayúsculas", "Uppercase section"))
                    .uppercase(true),
            );
        (
            p.tr(
                "Todo lo que contiene contenido es una tarjeta redondeada que flota sobre un tono más bajo. SectionLabel titula grupos dentro de ella.",
                "Everything that holds content is a rounded card floating on a lower tone. SectionLabel titles the groups inside it.",
            ),
            vec![
                p.example(p.tr("Tonos", "Tones"), Some(p.tr("Sobre bg, como en una app real.", "On bg, as in a real app.")), div().flex().child(tones), None),
                p.example(p.tr("Anidada · SectionLabel", "Nested · SectionLabel"), None, nested, Some("card")),
            ],
        )
    }

    fn c_meter(&mut self, p: &P) -> (&'static str, Vec<AnyElement>) {
        let t = &p.t;
        let c = t.colors;
        let row = |label: String, m: DitherMeter| {
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(16.0))
                .child(div().w(px(110.0)).child(p.caption(label)))
                .child(m)
        };
        let values = div().flex().flex_col().gap(px(10.0)).children(
            [None, Some(0.0), Some(0.3), Some(0.55), Some(1.0)]
                .into_iter()
                .map(|v| {
                    row(
                        v.map_or(p.tr("sin datos", "no data").to_string(), |v| {
                            format!("{:.0} %", v * 100.0)
                        }),
                        DitherMeter::new(t).value(v),
                    )
                }),
        );
        let live = div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(
                Slider::new("mt-slider", t)
                    .range(0.0, 1.0)
                    .value(self.demo.meter)
                    .step(0.01)
                    .width(260.0)
                    .on_change(upd(&p.this, |d, v| d.meter = v)),
            )
            .child(row(
                format!("{:.0} %", self.demo.meter * 100.0),
                DitherMeter::new(t).value(Some(self.demo.meter)),
            ))
            .child(row(
                "segments(16)".into(),
                DitherMeter::new(t)
                    .segments(16)
                    .value(Some(self.demo.meter)),
            ))
            .child(row(
                "accent(success)".into(),
                DitherMeter::new(t)
                    .accent(c.success)
                    .value(Some(self.demo.meter)),
            ))
            .child(row(
                "accent(warning)".into(),
                DitherMeter::new(t)
                    .accent(c.warning)
                    .value(Some(self.demo.meter)),
            ));
        (
            p.tr(
                "Medidor de segmentos en pixel art: el borde del valor se dibuja con dither. Para cuotas, uso de contexto y progreso que no necesita un número.",
                "Pixel-art segment meter: the value's edge is drawn with dither. For quotas, context usage and progress that needs no number.",
            ),
            vec![
                p.example(p.tr("Valores", "Values"), None, values, Some("meter")),
                p.example(p.tr("En vivo", "Live"), Some(p.tr("Mueve el slider.", "Move the slider.")), live, None),
            ],
        )
    }

    fn c_status(&mut self, p: &P) -> (&'static str, Vec<AnyElement>) {
        let t = &p.t;
        let glyphs = p.row(32.0).children(
            [
                (RowStatus::Working, p.tr("Trabajando", "Working")),
                (RowStatus::Waiting, p.tr("Esperando", "Waiting")),
                (RowStatus::Done, p.tr("Hecho", "Done")),
                (RowStatus::Error, "Error"),
            ]
            .into_iter()
            .map(|(s, label)| {
                p.cell(
                    label,
                    div()
                        .size(px(36.0))
                        .rounded(px(10.0))
                        .bg(t.colors.surface_2)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(StatusGlyph::new(t, s)),
                )
            }),
        );
        let spin = p
            .row(32.0)
            .child(p.cell("accent", Spinner::new(t.colors.accent)))
            .child(p.cell("muted", Spinner::new(t.colors.muted)))
            .child(
                p.cell(
                    p.tr("Junto a un botón", "Next to a button"),
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            Button::tonal("st-btn", t, p.tr("Publicando…", "Publishing…"))
                                .disabled(true),
                        )
                        .child(Spinner::new(t.colors.accent)),
                ),
            );
        (
            p.tr(
                "La marca de 16 px del ciclo de vida de una fila, y el spinner de barras. Son lo único que se anima en reposo, y solo mientras están en pantalla (con reducir movimiento se quedan quietos).",
                "The 16 px lifecycle mark of a row, and the bar spinner. They are the only things that animate at rest, and only while on screen (reduce motion freezes them).",
            ),
            vec![
                p.example("StatusGlyph", None, glyphs, Some("status")),
                p.example("Spinner", None, spin, None),
            ],
        )
    }

    fn c_empty(&mut self, p: &P) -> (&'static str, Vec<AnyElement>) {
        let t = &p.t;
        let c = t.colors;
        let full = div().rounded(px(14.0)).bg(c.bg).child(
            EmptyState::new(t, p.tr("Sin cambios", "No changes"))
                .icon(Icon::GitBranch)
                .body(p.tr(
                    "El árbol de trabajo está limpio.",
                    "The working tree is clean.",
                ))
                .action(
                    Button::tonal("es-refresh", t, p.tr("Actualizar", "Refresh")).on_click(noop),
                ),
        );
        let minimal =
            p.row(12.0)
                .child(
                    div().w(px(240.0)).rounded(px(14.0)).bg(c.bg).child(
                        EmptyState::new(t, p.tr("Sin resultados", "No results"))
                            .icon(Icon::Search)
                            .icon_size(16.0)
                            .padding_y(16.0),
                    ),
                )
                .child(
                    div().w(px(240.0)).rounded(px(14.0)).bg(c.bg).child(
                        EmptyState::new(t, p.tr("Solo título", "Title only")).padding_y(16.0),
                    ),
                );
        (
            p.tr(
                "El bloque centrado y apagado de «aquí no hay nada»: icono, título, cuerpo y una acción opcional. Solo el título es obligatorio.",
                "The centered, muted “nothing here” block: icon, title, body and an optional action. Only the title is required.",
            ),
            vec![
                p.example(p.tr("Completo", "Full"), None, full, Some("empty-state")),
                p.example(p.tr("Mínimo", "Minimal"), None, minimal, None),
            ],
        )
    }

    fn c_drop(&mut self, p: &P) -> (&'static str, Vec<AnyElement>) {
        let t = &p.t;
        let c = t.colors;
        let w = 300.0_f32.min(p.width - 48.0);
        let target =
            |id: &'static str, label: &'static str, forced: bool, h: f32, compact: bool| {
                div()
                    .relative()
                    .w(px(w))
                    .h(px(h))
                    .rounded(px(12.0))
                    .bg(c.bg)
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(8.0))
                    .child(mk_ui::icon(Icon::FolderOpen, 16.0, c.muted))
                    .child(p.caption(label))
                    .child(
                        DropZone::new(id, t, p.tr("Soltar para adjuntar", "Drop to attach"))
                            .forced(forced)
                            .compact(compact)
                            .on_drop(|_, _, _| {}),
                    )
            };
        let stage = p
            .row(24.0)
            .child(p.cell(
                p.tr(
                    "Reposo · arrastra archivos del Explorador",
                    "Rest · drag files from Explorer",
                ),
                target(
                    "dz-rest",
                    p.tr("Arrastra aquí", "Drag here"),
                    false,
                    120.0,
                    false,
                ),
            ))
            .child(p.cell(
                p.tr("Con archivos encima (forced)", "Files over it (forced)"),
                target(
                    "dz-on",
                    p.tr("Arrastra aquí", "Drag here"),
                    true,
                    120.0,
                    false,
                ),
            ))
            .child(p.cell(
                "compact(true)",
                target("dz-compact", "notes.md", true, 44.0, true),
            ));
        (
            p.tr(
                "Destino para archivos arrastrados desde el Explorador. Es una capa absoluta que no captura el puntero: solo se pinta mientras hay archivos encima.",
                "Target for files dragged from Explorer. It is an absolute overlay that never captures the pointer: it only paints while files are over it.",
            ),
            vec![p.example(p.tr("Estados", "States"), None, stage, Some("drop-zone"))],
        )
    }

    fn c_focus_card(&mut self, p: &P) -> (&'static str, Vec<AnyElement>) {
        let t = &p.t;
        let items = [
            (
                Icon::Terminal,
                p.tr("Terminal", "Terminal"),
                p.tr("Una sola pestaña", "A single tab"),
            ),
            (
                Icon::Layout,
                p.tr("Dividido", "Split"),
                p.tr("Dos paneles", "Two panes"),
            ),
            (
                Icon::Agents,
                p.tr("Agentes", "Agents"),
                p.tr("Chat y procesos", "Chat and processes"),
            ),
        ];
        let w = ((p.width - 48.0 - 24.0) / 3.0).clamp(150.0, 220.0);
        let cards =
            p.row(12.0)
                .children(items.into_iter().enumerate().map(|(ix, (ic, title, sub))| {
                    FocusCard::new(format!("fc-{ix}"), t)
                        .tone(CardTone::High)
                        .active(self.demo.focus_card == ix)
                        .on_click(click(&p.this, move |d| d.focus_card = ix))
                        .w(px(w))
                        .p(px(16.0))
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(mk_ui::icon(ic, 16.0, t.colors.text))
                        .child(div().font_weight(FontWeight::MEDIUM).child(title))
                        .child(p.caption(sub))
                }));
        let states = p
            .row(12.0)
            .child(
                p.cell(
                    p.tr("Reposo", "Rest"),
                    FocusCard::new("fc-rest", t)
                        .tone(CardTone::High)
                        .on_click(noop)
                        .p(px(14.0))
                        .child("tone(High)"),
                ),
            )
            .child(
                p.cell(
                    p.tr("Activa", "Active"),
                    FocusCard::new("fc-active", t)
                        .tone(CardTone::High)
                        .active(true)
                        .on_click(noop)
                        .p(px(14.0))
                        .child("active(true)"),
                ),
            )
            .child(
                p.cell(
                    p.tr("Foco de teclado", "Keyboard focus"),
                    FocusCard::new("fc-focus", t)
                        .tone(CardTone::High)
                        .on_click(noop)
                        .p(px(14.0))
                        .child("Tab"),
                ),
            );
        (
            p.tr(
                "Una tarjeta entera que se enfoca y se pulsa: Tab la alcanza, Enter o Espacio la activan. Para presets, plantillas y elecciones grandes.",
                "A whole card that takes focus and clicks: Tab reaches it, Enter or Space activate it. For presets, templates and large choices.",
            ),
            vec![
                p.example(p.tr("Elección", "Choice"), None, cards, Some("focus-card")),
                p.example(p.tr("Estados", "States"), None, states, None),
            ],
        )
    }

    fn c_selectable(&mut self, p: &P, _cx: &mut Context<Self>) -> (&'static str, Vec<AnyElement>) {
        let t = &p.t;
        self.demo.sync_selection(p.l);
        self.demo.selection.set_color(t.colors.text);
        let group = &self.demo.selection;
        let w = (p.width - 48.0).min(640.0);
        let body = group
            .container("sel-text", t)
            .w(px(w))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .text_size(px(14.0))
            .line_height(px(22.0))
            .children(SELECTABLE.iter().enumerate().map(|(ix, (es, en))| {
                div()
                    .w(px(w))
                    .child(SelectableText::new(group, ix, p.l.t(es, en)))
            }));
        (
            p.tr(
                "Texto con selección real para gpui 0.2.2: arrastrar, doble y triple clic, Mayús+clic, Ctrl+A y Ctrl+C, también entre párrafos.",
                "Text with real selection for gpui 0.2.2: drag, double and triple click, Shift+click, Ctrl+A and Ctrl+C, across paragraphs too.",
            ),
            vec![p.example(
                p.tr("Selecciona", "Select"),
                Some(p.tr("Prueba un triple clic o arrastra de un párrafo al siguiente.", "Try a triple click or drag from one paragraph to the next.")),
                body,
                Some("selectable-text"),
            )],
        )
    }
}
