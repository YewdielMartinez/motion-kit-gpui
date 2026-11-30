//! The code shown in the gallery. Every snippet is real code that compiles with the crate (so it
//! can never drift from the API): the text between `// [key]` and `// [/]` is what the page shows,
//! extracted from this very file by [`crate::code::snippet`].
//!
//! The functions are never called; they exist to be type-checked.
#![allow(dead_code, clippy::unwrap_used)]

use gpui::{
    AnyView, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement, Render, SharedString, StatefulInteractiveElement as _, Styled, Window, div, px,
};
use mk_icons::{FileIcon, file_icon};
use mk_panels::{PanelCtx, PanelId, PanelProvider, PanelRegistry, PanelZone, WidthClass};
use mk_theme::{Mode, Radius, Spacing, Theme, motion, rgb};
use mk_ui::{
    ActionSize, Button, Card, CardTone, Checkbox, DitherMeter, DropZone, EmptyState, FocusCard,
    Gap, GhostButton, Icon, IconButton, ListRow, Pill, Placement, Popover, RadioGroup, RadioRow,
    Rotation, RowStatus, SectionLabel, Segment, SegmentedControl, Segments, Select, SelectEvent,
    SelectOption, SelectableText, SelectionGroup, SettingRow, Slider, Spinner, StatusGlyph,
    SwatchRow, TextArea, TextField, TextFieldEvent, Toggle, Tooltip, VirtualList, icon,
};

/// The view the stateful snippets update (`this: Entity<Settings>`).
pub struct Settings {
    dark: bool,
    volume: f32,
    accent: usize,
    density: usize,
    agreed: bool,
    open: bool,
    selected: usize,
}

impl Render for Settings {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

fn colors(mode: Mode) -> impl IntoElement {
    // [colors]
    let theme = Theme::for_mode(mode).with_accent(0x7FCB8F);
    let c = theme.colors;
    div()
        .bg(c.bg)
        .child(Card::new(&theme).text_color(c.text).child("surface_1"))
        .child(div().text_color(c.muted).child("muted"))
    // [/]
}

fn typography(theme: &Theme) -> impl IntoElement {
    // [typography]
    let ty = theme.typography;
    div()
        .font_family(ty.ui_family) // DM Sans
        .text_size(px(ty.ui_size_md)) // 13
        .child("Interfaz")
        .child(
            div()
                .font_family(ty.mono_family) // Geist Mono
                .text_size(px(ty.mono_size))
                .child("cargo run -p mk-gallery"),
        )
    // [/]
}

fn spacing(theme: &Theme) -> impl IntoElement {
    // [spacing]
    div()
        .p(px(Spacing::S4)) // 16
        .gap(px(Spacing::S2)) // 8
        .rounded(px(Radius::PILL)) // 10
        .bg(theme.colors.surface_3)
    // [/]
}

fn radii(theme: &Theme) -> impl IntoElement {
    // [radii]
    Card::new(theme)
        .radius(Radius::MD) // 16: tarjeta flotante
        .child(div().rounded(px(Radius::CONTROL)).child("campo")) // 8
    // [/]
}

fn motion_demo() -> impl IntoElement {
    // [motion]
    use gpui::{Animation, AnimationExt as _};

    div().size(px(12.0)).with_animation(
        "dot",
        Animation::new(motion::duration::BASE).with_easing(motion::SHEET.easing()),
        |dot, t| dot.ml(px(240.0 * t)),
    )
    // [/]
}

fn icons(theme: &Theme) -> impl IntoElement {
    // [icons]
    // Application::new().with_assets(mk_icons::Assets) registra los SVG.
    div()
        .child(icon(Icon::Search, 16.0, theme.colors.muted))
        .child(file_icon(
            FileIcon::for_name("main.rs"),
            16.0,
            theme.colors.muted,
        ))
    // [/]
}

fn button_variants(theme: &Theme) -> impl IntoElement {
    // [button-variants]
    div()
        .flex()
        .gap(px(8.0))
        .child(Button::primary("save", theme, "Guardar").on_click(|_, _, _| {}))
        .child(Button::tonal("draft", theme, "Borrador").icon(Icon::Edit))
        .child(Button::ghost("cancel", theme, "Cancelar"))
        .child(GhostButton::new("clear", theme, "Limpiar").icon(Icon::Close))
    // [/]
}

fn button_states(theme: &Theme) -> impl IntoElement {
    // [button-states]
    div()
        .flex()
        .gap(px(8.0))
        .child(Button::tonal("off", theme, "Deshabilitado").disabled(true))
        .child(Button::tonal("tip", theme, "Con tooltip").tooltip("Ctrl+S"))
        .child(Button::tonal("skip", theme, "Fuera del Tab").focusable(false))
    // [/]
}

fn action_button(theme: &Theme) -> impl IntoElement {
    // [action-button]
    div()
        .flex()
        .gap(px(12.0))
        .child(Button::action("new", theme, "Nueva reserva").on_click(|_, _, _| {}))
        .child(
            Button::action("commit", theme, "Commit")
                .no_icon()
                .size(ActionSize::Lg),
        )
        .child(Button::action("off", theme, "Deshabilitado").disabled(true))
    // [/]
}

fn pill_tabs(theme: &Theme) -> impl IntoElement {
    // [pill-tabs]
    div()
        .flex()
        .gap(px(4.0))
        .child(
            Pill::new("t0", theme)
                .icon(Icon::Terminal)
                .label("crates")
                .active(true),
        )
        .child(
            Pill::new("t1", theme)
                .icon(Icon::Agents)
                .label("agent")
                .on_click(|_, _, _| {}),
        )
        .child(
            Pill::compact("branch", theme)
                .icon(Icon::GitBranch)
                .label("main")
                .tooltip("Rama main · limpia"),
        )
        .child(
            Pill::compact("tokens", theme)
                .label("Tokens 12.4M")
                .child(DitherMeter::new(theme).value(Some(0.42))),
        )
    // [/]
}

fn pill_nav(theme: &Theme, this: Entity<Settings>, selected: usize) -> impl IntoElement {
    // [pill-nav]
    div().flex().flex_col().gap(px(2.0)).children(
        ["Terminal", "Git", "Archivos"]
            .into_iter()
            .enumerate()
            .map(|(ix, label)| {
                let this = this.clone();
                Pill::new(format!("nav-{ix}"), theme)
                    .full_width(true)
                    .label(label)
                    .active(selected == ix)
                    .on_click(move |_, _, cx| {
                        this.update(cx, |s, cx| {
                            s.selected = ix;
                            cx.notify();
                        })
                    })
            }),
    )
    // [/]
}

fn icon_button(theme: &Theme) -> impl IntoElement {
    // [icon-button]
    div()
        .flex()
        .gap(px(4.0))
        .child(IconButton::new("term", theme, Icon::Terminal).active(true))
        .child(IconButton::new("files", theme, Icon::Files).tooltip("Archivos"))
        .child(
            IconButton::new("add", theme, Icon::Plus)
                .size(28.0)
                .emphasize_on_hover(true),
        )
        .child(IconButton::new("up", theme, Icon::ChevronDown).rotate(Rotation::Deg180))
    // [/]
}

fn segmented(theme: &Theme, this: Entity<Settings>, dark: bool) -> impl IntoElement {
    // [segmented]
    SegmentedControl::new("mode", theme, ["Claro", "Oscuro"])
        .selected(usize::from(dark))
        .on_change(move |ix, _, cx| {
            this.update(cx, |s, cx| {
                s.dark = ix == 1;
                cx.notify();
            })
        })
    // [/]
}

fn segmented_icons(theme: &Theme) -> impl IntoElement {
    // [segmented-icons]
    SegmentedControl::new(
        "view",
        theme,
        [
            Segment::new("Lista").icon(Icon::Files),
            Segment::new("Mapa").icon(Icon::Map),
        ],
    )
    .compact(true)
    .track(theme.colors.surface_2)
    // [/]
}

fn toggle(theme: &Theme, this: Entity<Settings>, on: bool) -> impl IntoElement {
    // [toggle]
    Toggle::new("dark", theme)
        .on(on)
        .on_change(move |on, _, cx| {
            this.update(cx, |s, cx| {
                s.dark = on;
                cx.notify();
            })
        })
    // [/]
}

fn slider(theme: &Theme, this: Entity<Settings>, volume: f32) -> impl IntoElement {
    // [slider]
    Slider::new("volume", theme)
        .range(0.0, 100.0)
        .value(volume)
        .default_value(60.0) // marca + doble clic para volver
        .step(1.0)
        .width(220.0)
        .on_change(move |v, _, cx| {
            this.update(cx, |s, cx| {
                s.volume = v;
                cx.notify();
            })
        })
    // [/]
}

fn swatch(theme: &Theme, this: Entity<Settings>, accent: usize) -> impl IntoElement {
    // [swatch]
    let accents = [0x00AAFF, 0x7FCB8F, 0xBC8CE8, 0xE0B96A, 0xE8707B].map(rgb);
    SwatchRow::new("accent", theme, accents)
        .selected(Some(accent))
        .on_select(move |ix, _, cx| {
            this.update(cx, |s, cx| {
                s.accent = ix;
                cx.notify();
            })
        })
    // [/]
}

fn checkbox(theme: &Theme, this: Entity<Settings>, agreed: bool) -> impl IntoElement {
    // [checkbox]
    Checkbox::new("diag", theme)
        .label("Enviar diagnósticos")
        .checked(agreed)
        .on_change(move |v, _, cx| {
            this.update(cx, |s, cx| {
                s.agreed = v;
                cx.notify();
            })
        })
    // [/]
}

fn radio_group(theme: &Theme, this: Entity<Settings>, density: usize) -> impl IntoElement {
    // [radio-group]
    RadioGroup::new("density", theme, ["Compacta", "Cómoda", "Amplia"])
        .selected(Some(density))
        .horizontal(true)
        .on_change(move |ix, _, cx| {
            this.update(cx, |s, cx| {
                s.density = ix;
                cx.notify();
            })
        })
    // [/]
}

fn radio_row(theme: &Theme, this: Entity<Settings>, density: usize) -> impl IntoElement {
    // [radio-row]
    // Una sola parada de Tab para el grupo; flechas para moverse, Espacio para elegir.
    RadioRow::new("model", 1, 3, theme)
        .selected(Some(density))
        .on_select(move |ix, _, cx| {
            this.update(cx, |s, cx| {
                s.density = ix;
                cx.notify();
            })
        })
        .child("Equilibrado")
    // [/]
}

fn select(theme: Theme, cx: &mut Context<Settings>) -> Entity<Select> {
    // [select]
    let select = cx.new(|cx| {
        Select::new("theme", theme, cx)
            .options([
                SelectOption::new("system", "Sistema"),
                SelectOption::new("dark", "Oscuro").detail("recomendado"),
                SelectOption::new("oled", "OLED").disabled(true),
            ])
            .with_value("dark")
            .width(220.0)
    });
    cx.subscribe(&select, |view, select, _: &SelectEvent, cx| {
        view.dark = select.read(cx).value().is_some_and(|v| v == "dark");
        cx.notify();
    })
    .detach();
    // [/]
    select
}

fn text_field(theme: Theme, cx: &mut Context<Settings>) -> Entity<TextField> {
    // [text-field]
    let name = cx.new(|cx| TextField::new(theme, cx).placeholder("Nombre del preset"));
    cx.subscribe(&name, |_view, field, event: &TextFieldEvent, cx| {
        if *event == TextFieldEvent::Changed {
            let blank = field.read(cx).is_blank();
            field.update(cx, |f, cx| f.set_error(blank.then_some("Obligatorio"), cx));
        }
    })
    .detach();
    // [/]
    name
}

fn text_field_variants(theme: Theme, cx: &mut Context<Settings>) -> Vec<Entity<TextField>> {
    // [text-field-variants]
    let path = cx.new(|cx| {
        TextField::new(theme, cx)
            .monospace(true)
            .with_text("C:\\src\\main.rs")
    });
    let secret = cx.new(|cx| TextField::new(theme, cx).password(true));
    let frozen = cx.new(|cx| {
        TextField::new(theme, cx)
            .read_only(true)
            .with_text("v0.1.0")
    });
    let notes = cx.new(|cx| TextArea::area(theme, cx).placeholder("Nota").lines(2, 5));
    // [/]
    vec![path, secret, frozen, notes]
}

fn tooltip(theme: &Theme) -> impl IntoElement {
    // [tooltip]
    div()
        .child(IconButton::new("info", theme, Icon::Info).tooltip("Facturable: 12.4M"))
        // Cualquier elemento con id acepta el mismo constructor:
        .child(
            div()
                .id("raw")
                .tooltip(Tooltip::text(theme, "Texto libre"))
                .child("?"),
        )
        // La burbuja sin hover, para documentación:
        .child(Tooltip::bubble(theme, "Facturable: 12.4M\nestimado"))
    // [/]
}

fn popover(theme: &Theme, this: Entity<Settings>, open: bool) -> impl IntoElement {
    // [popover]
    let toggle = this.clone();
    Popover::new("layout", theme)
        .open(open)
        .placement(Placement::BottomStart)
        .width(220.0)
        .on_dismiss(move |_, cx| {
            this.update(cx, |s, cx| {
                s.open = false;
                cx.notify();
            })
        })
        .trigger(
            Pill::new("layout-trigger", theme)
                .icon(Icon::Layout)
                .label("Disposición")
                .active(open)
                .on_click(move |_, _, cx| {
                    toggle.update(cx, |s, cx| {
                        s.open = !s.open;
                        cx.notify();
                    })
                }),
        )
        .child(SectionLabel::new(theme, "Presets"))
        .child(
            ListRow::new("compact", theme)
                .icon(Icon::Layout)
                .title("Compacta"),
        )
    // [/]
}

fn list_row(theme: &Theme) -> impl IntoElement {
    // [list-row]
    ListRow::new("job-1", theme)
        .title("Refactor del parser")
        .subtitle("kit · feat/parser")
        .meta("49m")
        .status(RowStatus::Working)
        .selected(true)
        .on_click(|_, _, _| {})
    // [/]
}

fn virtual_list(theme: &Theme) -> impl IntoElement {
    // [virtual-list]
    let theme = *theme;
    VirtualList::new("rows", 10_000, ListRow::HEIGHT, move |range, _, _| {
        range
            .map(|ix| {
                ListRow::new(("row", ix), &theme)
                    .title(format!("Fila {ix}"))
                    .into_any_element()
            })
            .collect()
    })
    .h(px(ListRow::HEIGHT * 5.0))
    // [/]
}

fn setting_row(theme: &Theme, narrow: bool) -> impl IntoElement {
    // [setting-row]
    SettingRow::new(theme, "Hook de estado", Toggle::new("hook", theme).on(true))
        .description("Avisa al terminal cuando un agente termina.")
        .error(None)
        .stacked(narrow)
    // [/]
}

fn card(theme: &Theme) -> impl IntoElement {
    // [card]
    Card::new(theme)
        .tone(CardTone::High, theme)
        .p(px(16.0))
        .child(SectionLabel::new(theme, "Apariencia"))
        .child("Contenido sobre surface_2")
    // [/]
}

fn meter(theme: &Theme) -> impl IntoElement {
    // [meter]
    div()
        .child(DitherMeter::new(theme).value(Some(0.55)))
        .child(DitherMeter::new(theme).value(None)) // sin datos
        .child(
            DitherMeter::new(theme)
                .segments(16)
                .accent(theme.colors.success)
                .value(Some(0.8)),
        )
    // [/]
}

fn status(theme: &Theme) -> impl IntoElement {
    // [status]
    div()
        .child(StatusGlyph::new(theme, RowStatus::Working)) // anima solo mientras se ve
        .child(StatusGlyph::new(theme, RowStatus::Waiting))
        .child(StatusGlyph::new(theme, RowStatus::Done))
        .child(StatusGlyph::new(theme, RowStatus::Error))
        .child(Spinner::new(theme.colors.accent))
    // [/]
}

fn empty_state(theme: &Theme) -> impl IntoElement {
    // [empty-state]
    EmptyState::new(theme, "Sin cambios")
        .icon(Icon::GitBranch)
        .body("El árbol de trabajo está limpio.")
        .action(Button::tonal("refresh", theme, "Actualizar").on_click(|_, _, _| {}))
    // [/]
}

fn drop_zone(theme: &Theme) -> impl IntoElement {
    // [drop-zone]
    // Último hijo de un contenedor relative(): lo cubre sin capturar el puntero.
    div()
        .relative()
        .h(px(120.0))
        .child("Arrastra archivos aquí")
        .child(
            DropZone::new("drop", theme, "Soltar para adjuntar archivos").on_drop(|paths, _, _| {
                let _ = paths.len();
            }),
        )
    // [/]
}

fn focus_card(theme: &Theme) -> impl IntoElement {
    // [focus-card]
    FocusCard::new("preset", theme)
        .tone(CardTone::Raised)
        .active(true)
        .on_click(|_, _, _| {})
        .p(px(16.0))
        .child("Tab + Enter / Espacio")
    // [/]
}

fn selectable(theme: &Theme, cx: &mut App) -> impl IntoElement {
    // [selectable-text]
    let group = SelectionGroup::new(cx); // guárdalo en el estado de la vista
    let mut segs = Segments::new();
    let a = segs.push("Primer párrafo seleccionable.", Gap::Block);
    let b = segs.push("Segundo párrafo: Ctrl+A, Ctrl+C.", Gap::Block);
    group.set_segments(segs);
    group
        .container("msg-1", theme)
        .child(SelectableText::new(
            &group,
            a,
            "Primer párrafo seleccionable.",
        ))
        .child(SelectableText::new(
            &group,
            b,
            "Segundo párrafo: Ctrl+A, Ctrl+C.",
        ))
    // [/]
}

// [panels]
struct Outline {
    ctx: PanelCtx,
}

impl Render for Outline {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let compact = self.ctx.width_class == WidthClass::Compact;
        div().child(if compact {
            "3 símbolos"
        } else {
            "fn main · struct App · impl Render"
        })
    }
}

struct OutlineProvider;

impl PanelProvider for OutlineProvider {
    fn id(&self) -> PanelId {
        PanelId::new("outline")
    }
    fn title(&self) -> SharedString {
        "Esquema".into()
    }
    fn icon(&self) -> Icon {
        Icon::Map
    }
    fn allowed_zones(&self) -> &'static [PanelZone] {
        &[PanelZone::Right, PanelZone::Sidebar]
    }
    fn build(&self, ctx: PanelCtx, _window: &mut Window, cx: &mut App) -> AnyView {
        cx.new(|_| Outline { ctx }).into()
    }
}

fn register(cx: &mut App) {
    let mut registry = PanelRegistry::default();
    registry.register(OutlineProvider);
    cx.set_global(registry);
}
// [/]
