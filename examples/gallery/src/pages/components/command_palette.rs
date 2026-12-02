//! command-palette page.

use gpui::{
    AnyElement, Context, Entity, FontWeight, HighlightStyle, SharedString, StyledText, Window, div,
    prelude::*, px,
};
use mk_theme::Theme;
use mk_ui::command_palette::{CommandGroup, CommandItem, CommandPalette, fuzzy_match};
use mk_ui::{Button, Card, CardTone, Icon, SectionLabel, TextField};

use crate::app::Gallery;
use crate::pages::P;

#[derive(Default)]
pub struct CommandPalettePageState {
    open: bool,
    input: Option<Entity<TextField>>,
    input_theme: Option<Theme>,
    last_command: Option<SharedString>,
}

fn ensure_input(
    st: &mut CommandPalettePageState,
    t: Theme,
    placeholder: &'static str,
    cx: &mut Context<Gallery>,
) -> Entity<TextField> {
    if let Some(tf) = &st.input {
        let needs_theme = st.input_theme != Some(t);
        if needs_theme {
            st.input_theme = Some(t);
            tf.update(cx, |f, cx| {
                f.set_theme(t, cx);
                f.set_placeholder(placeholder, cx);
            });
        }
        return tf.clone();
    }
    let tf = cx.new(|cx| TextField::new(t, cx).bare().placeholder(placeholder));
    st.input = Some(tf.clone());
    st.input_theme = Some(t);
    tf
}

fn match_preview_card(
    t: &Theme,
    query: &'static str,
    candidate: &'static str,
    note: &'static str,
) -> AnyElement {
    let c = t.colors;
    let hl_style = HighlightStyle {
        color: Some(c.accent.into()),
        font_weight: Some(FontWeight::SEMIBOLD),
        ..Default::default()
    };
    let m = fuzzy_match(query, candidate);
    let score_text = match &m {
        Some(hit) => format!("score {}", hit.score),
        None => "no match".to_string(),
    };
    let ranges: Vec<std::ops::Range<usize>> = m
        .map(|hit| {
            let mut out: Vec<std::ops::Range<usize>> = Vec::new();
            for pos in hit.positions {
                if let Some(ch) = candidate.get(pos..).and_then(|s| s.chars().next()) {
                    let end = pos + ch.len_utf8();
                    if let Some(last) = out.last_mut()
                        && last.end == pos
                    {
                        last.end = end;
                        continue;
                    }
                    out.push(pos..end);
                }
            }
            out
        })
        .unwrap_or_default();

    Card::new(t)
        .tone(CardTone::High, t)
        .p(px(14.0))
        .min_w(px(210.0))
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(SectionLabel::new(t, format!("query \"{query}\"")))
                .child(
                    div()
                        .font_family(t.typography.mono_family)
                        .text_size(px(11.0))
                        .text_color(c.muted)
                        .whitespace_nowrap()
                        .child(score_text),
                ),
        )
        .child(
            div()
                .text_size(px(14.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(c.text)
                .whitespace_nowrap()
                .child(
                    StyledText::new(candidate)
                        .with_highlights(ranges.into_iter().map(|r| (r, hl_style))),
                ),
        )
        .child(div().text_size(px(12.0)).text_color(c.muted).child(note))
        .into_any_element()
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let c = t.colors;
    let this = &p.this;
    let placeholder = p.tr("Buscar comando…", "Search command…");

    let (is_open, tf, last_command) = {
        let st = g.state::<CommandPalettePageState>();
        let tf = ensure_input(st, *t, placeholder, cx);
        (st.open, tf, st.last_command.clone())
    };

    let pick = |label: &'static str| {
        let this = this.clone();
        move |_: &mut Window, cx: &mut gpui::App| {
            this.update(cx, |g, cx| {
                g.state::<CommandPalettePageState>().last_command = Some(label.into());
                cx.notify();
            });
        }
    };

    let open_btn = Button::primary(
        "cmd-palette-open-btn",
        t,
        p.tr("Abrir paleta (Ctrl+K)", "Open palette (Ctrl+K)"),
    )
    .icon(Icon::Search)
    .on_click({
        let this = this.clone();
        move |_, _, cx| {
            this.update(cx, |g, cx| {
                g.state::<CommandPalettePageState>().open = true;
                cx.notify();
            });
        }
    });

    let status_note = match last_command {
        Some(cmd) => format!("{} {cmd}", p.tr("Último comando:", "Last command:")),
        None => p
            .tr(
                "Escribe para filtrar; ↑/↓/Inicio/Fin navegan, Enter ejecuta y Esc devuelve el foco.",
                "Type to filter; Up/Down/Home/End navigate, Enter runs and Esc restores focus.",
            )
            .to_string(),
    };

    let palette = CommandPalette::new("gallery-command-palette", t)
        .open(is_open)
        .input(tf)
        .empty_label(p.tr("Sin resultados", "No results"))
        .on_dismiss({
            let this = this.clone();
            move |_, cx| {
                this.update(cx, |g, cx| {
                    g.state::<CommandPalettePageState>().open = false;
                    cx.notify();
                });
            }
        })
        .groups([
            CommandGroup::new(
                p.tr("Navegación", "Navigation"),
                [
                    CommandItem::new("open-file", p.tr("Abrir archivo", "Open file"))
                        .icon(Icon::Files)
                        .shortcut("Ctrl+P")
                        .keywords("search quick open")
                        .on_select(pick(p.tr("Abrir archivo", "Open file"))),
                    CommandItem::new("git-branch", p.tr("Cambiar rama Git", "Switch Git branch"))
                        .description(p.tr(
                            "Checkout o creación rápida de rama",
                            "Quick branch checkout or create",
                        ))
                        .icon(Icon::GitBranch)
                        .shortcut("Ctrl+B")
                        .keywords("checkout branch")
                        .on_select(pick(p.tr("Cambiar rama Git", "Switch Git branch"))),
                    CommandItem::new("new-term", p.tr("Nueva terminal", "New terminal"))
                        .icon(Icon::Terminal)
                        .shortcut("Ctrl+`")
                        .keywords("shell console")
                        .on_select(pick(p.tr("Nueva terminal", "New terminal"))),
                ],
            ),
            CommandGroup::new(
                p.tr("Espacio de trabajo", "Workspace"),
                [
                    CommandItem::new("new-file", p.tr("Nuevo archivo", "New file"))
                        .icon(Icon::Plus)
                        .shortcut("Ctrl+N")
                        .on_select(pick(p.tr("Nuevo archivo", "New file"))),
                    CommandItem::new("settings", p.tr("Abrir ajustes", "Open settings"))
                        .icon(Icon::Settings)
                        .shortcut("Ctrl+,")
                        .on_select(pick(p.tr("Abrir ajustes", "Open settings"))),
                    CommandItem::new(
                        "locked-cmd",
                        p.tr("Acción deshabilitada", "Disabled action"),
                    )
                    .icon(Icon::Procs)
                    .disabled(true),
                ],
            ),
        ]);

    let stage = div()
        .on_key_down({
            let this = this.clone();
            move |ev, _, cx| {
                let m = ev.keystroke.modifiers;
                if (m.control || m.platform) && !m.alt && !m.shift && ev.keystroke.key == "k" {
                    this.update(cx, |g, cx| {
                        g.state::<CommandPalettePageState>().open = true;
                        cx.notify();
                    });
                    cx.stop_propagation();
                }
            }
        })
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(
            p.row(16.0)
                .items_center()
                .child(open_btn)
                .child(p.caption(status_note)),
        )
        .child(palette);

    let matches_stage = p
        .row(12.0)
        .child(match_preview_card(
            t,
            "abr",
            "Abrir archivo",
            p.tr(
                "Prefijo directo (máxima puntuación)",
                "Direct prefix (top score)",
            ),
        ))
        .child(match_preview_card(
            t,
            "nf",
            "New File",
            p.tr("Inicio de palabras (acrónimo)", "Word starts (acronym)"),
        ))
        .child(match_preview_card(
            t,
            "ñú",
            "Ñandú rápido",
            p.tr(
                "Unicode UTF-8 case-insensitive",
                "Case-insensitive UTF-8 Unicode",
            ),
        ));

    let parity_note = div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .text_size(px(13.0))
        .line_height(px(20.0))
        .text_color(c.muted)
        .child(p.tr(
            "• Web usa <dialog>, backdrop-filter: blur(24px) y morph desde el botón; GPUI usa scrim + surface_2 con elevation::shadow y entrada POP (250 ms) más filas escalonadas con Enter::Rise + Stagger::MENU (hasta 12 filas).",
            "• Web uses <dialog>, backdrop-filter: blur(24px) and button morph; GPUI uses scrim + surface_2 with elevation::shadow and a 250 ms POP entrance plus Enter::Rise + Stagger::MENU rows (up to 12 rows).",
        ))
        .child(p.tr(
            "• Las coincidencias de fuzzy_match se resaltan con StyledText en c.accent (SemiBold) y la fila activa usa theme.selected_fill() + theme.on_selected().",
            "• fuzzy_match hits highlight via StyledText in c.accent (SemiBold) and the active row uses theme.selected_fill() + theme.on_selected().",
        ));

    p.section_page(
        p.tr(
            "Paleta modal de comandos con búsqueda difusa Unicode, resultados agrupados en ScrollArea, entrada escalonada y navegación completa desde el campo de texto.",
            "Modal command palette with Unicode fuzzy search, grouped results in ScrollArea, staggered entrance, and full keyboard navigation while typing.",
        ),
        vec![
            p.example(
                p.tr("Paleta interactiva", "Interactive palette"),
                Some(p.tr(
                    "Abre la paleta para filtrar grupos, saltar ítems deshabilitados y restaurar el foco al cerrar.",
                    "Open the palette to filter groups, skip disabled items, and restore focus on close.",
                )),
                stage,
                Some("command-palette"),
            ),
            p.example(
                p.tr("Motor fuzzy_match", "fuzzy_match engine"),
                Some(p.tr(
                    "Subsecuencia case-insensitive con bonificación por prefijo, inicio de palabra y caracteres contiguos.",
                    "Case-insensitive subsequence matching with prefix, word-start, and contiguous bonuses.",
                )),
                matches_stage,
                None,
            ),
            p.example(
                p.tr("Nota de paridad", "Parity note"),
                None,
                parity_note,
                None,
            ),
        ],
    )
}

/// `--open`: opens the command palette overlay.
pub fn open(g: &mut Gallery, _window: &mut Window, cx: &mut Context<Gallery>) {
    let t = g.theme;
    let placeholder = g.lang.t("Buscar comando…", "Search command…");
    let st = g.state::<CommandPalettePageState>();
    ensure_input(st, t, placeholder, cx);
    st.open = true;
}
