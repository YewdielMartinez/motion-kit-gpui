//! theme_picker page.

use std::time::Instant;

use gpui::{AnyElement, Context, FontWeight, Window, div, prelude::*, px};
use mk_theme::{Palette, PaletteId, Theme, rgb};
use mk_ui::{Button, ButtonSize, GhostButton, Icon, ThemePicker, Toggle, motion};

use crate::app::Gallery;
use crate::pages::P;

#[derive(Clone, Copy)]
struct ThemePickerPageState {
    selected: PaletteId,
    show_hidden: bool,
    entered_at: Option<Instant>,
}

impl Default for ThemePickerPageState {
    fn default() -> Self {
        Self {
            selected: PaletteId::Neogreen,
            show_hidden: false,
            entered_at: None,
        }
    }
}

const STATE_PALETTES: [Palette; 3] = [
    *PaletteId::Blue.palette(),
    *PaletteId::Purple.palette(),
    *PaletteId::Neogreen.palette(),
];

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let c = t.colors;
    let st = *g.state::<ThemePickerPageState>();
    let palette = st.selected.palette();
    let preview = Theme::from_palette(st.selected, p.t.mode);
    let pc = preview.colors;

    let this_pick = p.this.clone();
    let picker = ThemePicker::new("tp-live", t)
        .show_hidden(st.show_hidden)
        .selected(st.selected)
        .entered_at(st.entered_at)
        .on_select(move |id, _, cx| {
            this_pick.update(cx, |g, cx| {
                g.state::<ThemePickerPageState>().selected = id;
                cx.notify();
            });
        });

    let this_hidden = p.this.clone();
    let hidden_toggle = Toggle::new("tp-show-hidden", t)
        .on(st.show_hidden)
        .on_change(move |on, _, cx| {
            this_hidden.update(cx, |g, cx| {
                g.state::<ThemePickerPageState>().show_hidden = on;
                cx.notify();
            });
        });

    let this_replay = p.this.clone();
    let replay_btn = GhostButton::new("tp-replay", t, p.tr("Reproducir entrada", "Replay entry"))
        .icon(Icon::Update)
        .on_click(move |_, _, cx| {
            this_replay.update(cx, |g, cx| {
                g.state::<ThemePickerPageState>().entered_at = Some(motion::now());
                cx.notify();
            });
        });

    let preview_swatches = [
        ("bg", pc.bg),
        ("surface", pc.surface_2),
        ("accent", pc.accent),
        ("strong", pc.accent_strong),
    ];

    let preview_card = div()
        .w_full()
        .max_w(px(520.0))
        .p(px(16.0))
        .rounded(px(14.0))
        .bg(pc.surface_1)
        .border_1()
        .border_color(pc.outline_soft)
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_size(px(14.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pc.text)
                                .whitespace_nowrap()
                                .child(palette.name),
                        )
                        .child(
                            div()
                                .px(px(8.0))
                                .h(px(22.0))
                                .rounded_full()
                                .bg(preview.selected_fill())
                                .text_color(preview.on_selected())
                                .text_size(px(11.0))
                                .font_weight(FontWeight::MEDIUM)
                                .flex()
                                .items_center()
                                .whitespace_nowrap()
                                .child(palette.slug),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .children(preview_swatches.into_iter().map(|(_, col)| {
                            div()
                                .size(px(14.0))
                                .rounded_full()
                                .bg(col)
                                .border_1()
                                .border_color(pc.outline_soft)
                        })),
                ),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .min_w(px(0.0))
                        .text_size(px(12.5))
                        .text_color(pc.muted)
                        .child(format!(
                            "from_palette · {:?} · #{:06X}",
                            p.t.mode, palette.seed
                        )),
                )
                .child(
                    Button::primary(
                        "tp-preview-action",
                        &preview,
                        p.tr("Aplicar tema", "Apply theme"),
                    )
                    .size(ButtonSize::Sm)
                    .focusable(false),
                ),
        );

    let live = div()
        .w_full()
        .flex()
        .flex_col()
        .items_start()
        .gap(px(16.0))
        .child(
            p.row(16.0)
                .items_center()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(hidden_toggle)
                        .child(
                            div()
                                .text_size(px(12.5))
                                .text_color(c.text)
                                .whitespace_nowrap()
                                .child(p.tr("Mostrar ocultas (19)", "Show hidden (19)")),
                        ),
                )
                .child(replay_btn),
        )
        .child(picker)
        .child(preview_card)
        .child(div().text_size(px(12.0)).text_color(c.muted).child(p.tr(
            "Teclado: Tab · ← / → · Enter / Space",
            "Keyboard: Tab · ← / → · Enter / Space",
        )));

    let states = p
        .row(24.0)
        .child(
            p.cell(
                p.tr("Reposo", "Rest"),
                ThemePicker::new("tp-rest", t)
                    .palettes(&STATE_PALETTES)
                    .selected(PaletteId::Blue)
                    .on_select(|_, _, _| {}),
            ),
        )
        .child(
            p.cell(
                p.tr("Foco de teclado (2.º)", "Keyboard focus (2nd)"),
                ThemePicker::new("tp-focus", t)
                    .palettes(&STATE_PALETTES)
                    .selected(PaletteId::Blue)
                    .on_select(|_, _, _| {}),
            ),
        )
        .child(
            p.cell(
                p.tr("Deshabilitado", "Disabled"),
                ThemePicker::new("tp-disabled", t)
                    .palettes(&STATE_PALETTES)
                    .selected(PaletteId::Neogreen)
                    .disabled(true)
                    .on_select(|_, _, _| {}),
            ),
        )
        .child(
            p.cell(
                p.tr("Semilla activa", "Active seed"),
                div()
                    .size(px(32.0))
                    .rounded(px(10.0))
                    .bg(rgb(palette.seed))
                    .border_2()
                    .border_color(t.focus_ring()),
            ),
        );

    p.section_page(
        p.tr(
            "Selector de paletas de color: bolas de 32 px (radio 16 px) que pasan a cuadrado redondeado (radio 10 px, 500 ms SWATCH) al elegirse, con entrada escalonada (260 ms + 10 ms por bola), press_squash y navegación por teclado.",
            "Color palette picker: 32 px swatches (16 px radius) morphing into rounded squares (10 px radius, 500 ms SWATCH) when selected, with staggered entry (260 ms + 10 ms per swatch), press_squash, and full keyboard navigation.",
        ),
        vec![
            p.example(
                p.tr("Paletas y vista previa", "Palettes and preview"),
                Some(p.tr(
                    "Por defecto muestra las 10 paletas visibles; show_hidden(true) añade las 9 ocultas. La tarjeta inferior aplica Theme::from_palette en vivo.",
                    "Shows the 10 visible palettes by default; show_hidden(true) adds the 9 hidden ones. The card below applies Theme::from_palette live.",
                )),
                live,
                Some("theme-picker"),
            ),
            p.example(p.tr("Estados", "States"), None, states, None),
        ],
    )
}
