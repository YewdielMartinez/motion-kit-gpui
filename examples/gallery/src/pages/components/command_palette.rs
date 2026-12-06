//! command-palette page.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, Bounds, Context, Entity, FontWeight, HighlightStyle, Pixels, SharedString,
    StyledText, Window, canvas, div, prelude::*, px,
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
    /// Where the open button was painted: the palette grows out of it.
    origin: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// The anchored (popover) variant.
    anchored_open: bool,
    anchor: Rc<Cell<Option<Bounds<Pixels>>>>,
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

    let (is_open, tf, last_command, origin, anchored_open, anchor) = {
        let st = g.state::<CommandPalettePageState>();
        let tf = ensure_input(st, *t, placeholder, cx);
        (
            st.open,
            tf,
            st.last_command.clone(),
            st.origin.clone(),
            st.anchored_open,
            st.anchor.clone(),
        )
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
        .origin(origin.get())
        .origin_color(Some(t.colors.accent_strong))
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
                .child({
                    let track = origin;
                    div().relative().child(open_btn).child(
                        canvas(move |b, _, _| track.set(Some(b)), |_, (), _, _| {})
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full(),
                    )
                })
                .child(p.caption(status_note)),
        )
        .child(palette);

    // The popover variant: anchored to its button, rows already filtered by the host.
    let anchored_btn = Button::tonal(
        "cmd-palette-anchored-btn",
        t,
        p.tr("Paneles ▾ (anclada)", "Panels ▾ (anchored)"),
    )
    .on_click({
        let this = this.clone();
        move |_, _, cx| {
            this.update(cx, |g, cx| {
                let st = g.state::<CommandPalettePageState>();
                st.anchored_open = !st.anchored_open;
                cx.notify();
            });
        }
    });
    let anchored_palette = CommandPalette::new("gallery-command-palette-anchored", t)
        .open(anchored_open)
        .anchor_to(anchor.get().unwrap_or_default())
        .width(px(340.0))
        .filtered_externally(true)
        .query("")
        .placeholder(p.tr("Buscar panel…", "Search panel…"))
        .on_dismiss({
            let this = this.clone();
            move |_, cx| {
                this.update(cx, |g, cx| {
                    g.state::<CommandPalettePageState>().anchored_open = false;
                    cx.notify();
                });
            }
        })
        .items(
            [
                ("terminal", "Terminal", Icon::Terminal),
                ("git", "Git", Icon::GitBranch),
                ("notes", p.tr("Notas", "Notes"), Icon::Files),
                ("settings", p.tr("Ajustes", "Settings"), Icon::Settings),
            ]
            .into_iter()
            .map(|(id, label, icon)| {
                CommandItem::new(id, label)
                    .icon(icon)
                    .on_select(pick(label))
            }),
        );
    let anchored_stage = div()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(p.row(16.0).items_center().child({
            let track = anchor;
            div().relative().child(anchored_btn).child(
                canvas(move |b, _, _| track.set(Some(b)), |_, (), _, _| {})
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
            )
        }))
        .child(anchored_palette);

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
            "• Como en el web, el panel crece desde el botón que lo abre (0,7 s) y se pliega de vuelta al cerrar (0,5 s); las filas crecen con el panel y solo las filas nuevas suben (350 ms, 25 ms entre filas). Cristal casi negro en oscuro, surface_2 al 92 % en claro; GPUI no tiene backdrop-filter.",
            "• As on the web, the panel grows out of the button that opens it (0.7 s) and folds back on close (0.5 s); rows grow with the panel and only new rows rise in (350 ms, 25 ms apart). Near-black glass in dark, surface_2 at 92 % in light; GPUI has no backdrop-filter.",
        ))
        .child(p.tr(
            "• Las letras que coinciden se marcan en ámbar (<mark> del web) y una píldora se desliza bajo la fila activa (300 ms, swatch).",
            "• Matched letters are marked in amber (the web's <mark>) and a pill glides under the active row (300 ms, swatch).",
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
                p.tr("Anclada a un botón + filtrado externo", "Anchored to a button + external filtering"),
                Some(p.tr(
                    ".anchor_to(bounds) la abre como popover bajo el botón (se voltea y se recorta en los bordes; el fondo no se tiñe). .filtered_externally(true) muestra tal cual las filas que le das, sin volver a filtrar.",
                    ".anchor_to(bounds) opens it as a popover under the button (it flips and clamps at the edges; the backdrop is not tinted). .filtered_externally(true) shows the rows you give it as they are, without matching again.",
                )),
                anchored_stage,
                None,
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
