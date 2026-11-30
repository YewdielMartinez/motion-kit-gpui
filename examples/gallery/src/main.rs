//! Gallery of every mk_ui component (and the mk_icons set).
//!
//! ```text
//! cargo run -p gallery --release -- [dark|light|oled] [--closed] [--rings] [--select-open]
//! ```
//!
//! The popover starts open (so screenshots show it); `--closed` starts it closed. Click the
//! "Layout" pill to toggle it, Esc or a click outside closes it.
//!
//! Screenshot flags (no input injection needed): `--rings` forces the keyboard focus ring on a
//! sample of controls and focuses the first text field; `--select-open` opens the select.
//! Everything is also reachable with the keyboard: Tab / Shift+Tab, Enter / Space, arrows.

use gpui::{
    App, Application, Bounds, Context, Entity, IntoElement, Render, Window, WindowBounds,
    WindowOptions, div, prelude::*, px, size,
};
use mk_icons::{Assets, FileIcon, file_icon};
use mk_theme::{Mode, Theme, rgb};
use mk_ui::{
    ActionSize, Button, Card, CardTone, Checkbox, DitherMeter, EmptyState, FocusCard, GhostButton,
    Icon, IconButton, ListRow, Pill, Placement, Popover, RadioGroup, RadioRow, Rotation, RowStatus,
    SectionLabel, SegmentedControl, Select, SelectOption, Slider, Spinner, SwatchRow, TextArea,
    TextField, Toggle, Tooltip, UniformListScrollHandle, VirtualList, icon,
};

struct Gallery {
    theme: Theme,
    mode_ix: usize,
    reduce_motion: bool,
    sidebar_alpha: f32,
    accent_ix: usize,
    popover_open: bool,
    row_sel: usize,
    active_rail: usize,
    scroll: UniformListScrollHandle,
    name: Entity<TextField>,
    long_path: Entity<TextField>,
    invalid: Entity<TextField>,
    secret: Entity<TextField>,
    frozen: Entity<TextField>,
    notes: Entity<TextArea>,
    select: Entity<Select>,
    select_long: Entity<Select>,
    agreed: bool,
    density: usize,
    radio_row: usize,
    nav_row: usize,
    flagged: Entity<TextField>,
}

impl Gallery {
    fn new(mode: Mode, popover_open: bool, cx: &mut Context<Self>) -> Self {
        let t = Theme::for_mode(mode);
        let name = cx.new(|cx| {
            TextField::new(t, cx)
                .placeholder("Preset name")
                .with_text("Workbench")
        });
        let long_path = cx.new(|cx| {
            TextField::new(t, cx).monospace(true).with_text(
                "C:\\Users\\someone\\projects\\motion-kit-gpui\\crates\\mk_ui\\src\\text_field\\element.rs",
            )
        });
        let invalid = cx.new(|cx| TextField::new(t, cx).with_text("feat/ui kit"));
        invalid.update(cx, |f, cx| {
            f.set_error(Some("Branch names cannot contain spaces"), cx)
        });
        let secret = cx.new(|cx| TextField::new(t, cx).password(true).with_text("hunter2"));
        let frozen = cx.new(|cx| {
            TextField::new(t, cx)
                .read_only(true)
                .with_text("settings.toml (read only)")
        });
        let notes = cx.new(|cx| {
            TextArea::area(t, cx)
                .placeholder("Note for the reviewer")
                .with_text("Check how presets are deleted.\nIf it fails, open an issue.")
                .lines(2, 5)
        });
        let select = cx.new(|cx| {
            Select::new("gal-select", t, cx)
                .options([
                    SelectOption::new("system", "System"),
                    SelectOption::new("dark", "Dark").detail("recommended"),
                    SelectOption::new("light", "Light"),
                    SelectOption::new("oled", "OLED").disabled(true),
                ])
                .with_value("dark")
                .width(220.0)
        });
        let select_long = cx.new(|cx| {
            Select::new("gal-select-long", t, cx)
                .options((0..120).map(|i| {
                    SelectOption::new(
                        format!("font-{i}"),
                        format!("A typeface family with an absurdly long name, number {i}"),
                    )
                }))
                .with_value("font-7")
                .max_w(260.0)
        });
        let flagged = cx.new(|cx| TextField::new(t, cx).with_text("no message, border only"));
        flagged.update(cx, |f, cx| f.set_invalid(true, cx));
        Self {
            flagged,
            radio_row: 1,
            nav_row: 1,
            name,
            long_path,
            invalid,
            secret,
            frozen,
            notes,
            select,
            select_long,
            agreed: true,
            density: 1,
            theme: Theme::for_mode(mode),
            mode_ix: match mode {
                Mode::Dark => 1,
                Mode::Light => 2,
                Mode::Oled => 1,
            },
            reduce_motion: false,
            sidebar_alpha: 35.0,
            accent_ix: 0,
            popover_open,
            row_sel: 1,
            active_rail: 0,
            scroll: UniformListScrollHandle::new(),
        }
    }

    fn row_data(ix: usize) -> (&'static str, &'static str, &'static str, RowStatus) {
        const TITLES: [&str; 6] = [
            "Refactor the parser",
            "Process panel",
            "Move the status bar to the kit",
            "Review costs per branch",
            "Layout persistence",
            "Viewer with highlighting",
        ];
        const SUBS: [&str; 6] = [
            "kit · feat/parser",
            "kit · procs",
            "kit · main",
            "kit · billing",
            "kit · store",
            "kit · viewer",
        ];
        const META: [&str; 6] = ["49m", "12m", "2h", "3m", "1h", "8m"];
        const ST: [RowStatus; 6] = [
            RowStatus::Working,
            RowStatus::Waiting,
            RowStatus::Done,
            RowStatus::Error,
            RowStatus::Done,
            RowStatus::Working,
        ];
        let i = ix % 6;
        (TITLES[i], SUBS[i], META[i], ST[i])
    }
}

impl Render for Gallery {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let c = t.colors;
        let this = cx.entity();
        for f in [
            &self.name,
            &self.long_path,
            &self.invalid,
            &self.secret,
            &self.frozen,
            &self.flagged,
        ] {
            f.update(cx, |f, cx| f.set_theme(t, cx));
        }
        self.notes.update(cx, |f, cx| f.set_theme(t, cx));
        for s in [&self.select, &self.select_long] {
            s.update(cx, |s, cx| s.set_theme(t, cx));
        }

        // --- column 1: actions + feedback -------------------------------------------------
        let tabs = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(4.0))
            .child(
                Pill::new("t0", &t)
                    .icon(Icon::Terminal)
                    .label("crates")
                    .active(true),
            )
            .child(
                Pill::new("t1", &t)
                    .icon(Icon::Agents)
                    .label("agent")
                    .on_click(|_, _, _| {}),
            )
            .child(
                Pill::new("t2", &t)
                    .icon(Icon::Files)
                    .label("docs")
                    .on_click(|_, _, _| {}),
            )
            .child(
                IconButton::new("plus", &t, Icon::Plus)
                    .size(28.0)
                    .emphasize_on_hover(true),
            );

        let chips = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .child(Pill::compact("c0", &t).icon(Icon::GitBranch).label("main").tooltip("Branch main · clean"))
            .child(
                Pill::compact("c1", &t)
                    .label("Tokens 12.4M · week")
                    .child(DitherMeter::new(&t).value(Some(0.42)))
                    .tooltip("Billable: 12.4M\nInput 1.2M · Output 2.1M · Cache (write) 9.1M\nCache reads: 84M (not counted)\nestimated"),
            )
            .child(Pill::compact("c2", &t).label("RAM 76 MB"));

        let rail = (0..5).fold(div().flex().flex_row().gap(px(4.0)), |row, i| {
            let this = this.clone();
            let icons = [
                Icon::Terminal,
                Icon::Files,
                Icon::GitBranch,
                Icon::Agents,
                Icon::History,
            ];
            row.child(
                IconButton::new(format!("rail{i}"), &t, icons[i])
                    .active(self.active_rail == i)
                    .tooltip("Icon button")
                    .on_click(move |_, _, cx| {
                        this.update(cx, |g, cx| {
                            g.active_rail = i;
                            cx.notify();
                        });
                    }),
            )
        });

        let buttons = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .child(Button::primary("b0", &t, "Primary").on_click(|_, _, _| {}))
            .child(Button::tonal("b1", &t, "Tonal").on_click(|_, _, _| {}))
            .child(Button::ghost("b2", &t, "Ghost").on_click(|_, _, _| {}))
            .child(
                GhostButton::new("b3", &t, "Clear")
                    .icon(Icon::Close)
                    .on_click(|_, _, _| {}),
            );
        let buttons2 = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .child(Button::primary("b4", &t, "New thread").icon(Icon::Plus))
            .child(Button::primary("b5", &t, "Disabled").disabled(true));

        let tone_chip = |label: &'static str, fill: gpui::Rgba| {
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(div().size(px(14.0)).rounded_full().bg(fill))
                .child(div().text_size(px(12.0)).text_color(c.muted).child(label))
        };
        let actions = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(12.0))
            .child(Button::action("a0", &t, "New booking").on_click(|_, _, _| {}))
            .child(
                Button::action("a1", &t, "Commit")
                    .no_icon()
                    .size(ActionSize::Lg),
            )
            .child(Button::action("a2", &t, "Disabled").disabled(true));
        let action_tones = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(14.0))
            .child(tone_chip("rest", c.accent_strong))
            .child(tone_chip("hover", c.accent_strong_hover))
            .child(tone_chip("press", c.accent_strong_press))
            .child(tone_chip("signal", c.accent));

        let meters = div().flex().flex_col().gap(px(8.0)).children(
            [None, Some(0.0), Some(0.3), Some(0.55), Some(1.0)]
                .into_iter()
                .map(|v| {
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(12.0))
                        .child(
                            div()
                                .w(px(64.0))
                                .text_size(px(12.0))
                                .text_color(c.muted)
                                .child(v.map_or("no data".to_string(), |v| {
                                    format!("{:.0} %", v * 100.0)
                                })),
                        )
                        .child(DitherMeter::new(&t).value(v))
                }),
        );

        let status = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(20.0))
            .children(
                [
                    (RowStatus::Working, "working"),
                    (RowStatus::Waiting, "waiting"),
                    (RowStatus::Done, "done"),
                    (RowStatus::Error, "error"),
                ]
                .into_iter()
                .map(|(s, l)| {
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .child(mk_ui::StatusGlyph::new(&t, s))
                        .child(div().text_size(px(12.0)).text_color(c.muted).child(l))
                }),
            );

        let col1 = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .w(px(360.0))
            .child(SectionLabel::new(&t, "Pills · tabs"))
            .child(tabs)
            .child(SectionLabel::new(&t, "Pills · status bar"))
            .child(chips)
            .child(SectionLabel::new(&t, "IconButton (rail)"))
            .child(rail)
            .child(SectionLabel::new(&t, "Button"))
            .child(buttons)
            .child(buttons2)
            .child(SectionLabel::new(
                &t,
                "Action (accent_strong · max. 1 per view)",
            ))
            .child(actions)
            .child(action_tones)
            .child(SectionLabel::new(&t, "DitherMeter"))
            .child(meters)
            .child(SectionLabel::new(&t, "Status"))
            .child(status)
            .child(SectionLabel::new(&t, "Spinner"))
            .child(Spinner::new(c.accent));

        // --- column 2: settings + popover + tooltip ---------------------------------------
        let setting = |label: &'static str, control: gpui::AnyElement| {
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(div().text_size(px(13.0)).text_color(c.text).child(label))
                .child(control)
        };
        let accents = [0x00AAFF, 0x7FCB8F, 0xBC8CE8, 0xE0B96A, 0xE8707B, 0x4FC9D6].map(rgb);
        let settings = Card::new(&t)
            .p(px(16.0))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(SectionLabel::new(&t, "Appearance"))
            .child(setting(
                "Theme",
                SegmentedControl::new("theme", &t, ["System", "Dark", "Light"])
                    .selected(self.mode_ix)
                    .track(c.surface_2)
                    .on_change({
                        let this = this.clone();
                        move |ix, _, cx| {
                            this.update(cx, |g, cx| {
                                g.mode_ix = ix;
                                if ix == 1 {
                                    g.theme = Theme::dark();
                                } else if ix == 2 {
                                    g.theme = Theme::light();
                                }
                                cx.notify();
                            });
                        }
                    })
                    .into_any_element(),
            ))
            .child(setting(
                "Reduce motion",
                Toggle::new("reduce", &t)
                    .on(self.reduce_motion)
                    .on_change({
                        let this = this.clone();
                        move |on, _, cx| {
                            mk_ui::set_reduced_motion(on);
                            this.update(cx, |g, cx| {
                                g.reduce_motion = on;
                                cx.notify();
                            });
                        }
                    })
                    .into_any_element(),
            ))
            .child(setting(
                "Breadcrumb in the titlebar",
                Toggle::new("crumb", &t).on(true).into_any_element(),
            ))
            .child(setting(
                "Sidebar translucency",
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        Slider::new("alpha", &t)
                            .range(0.0, 100.0)
                            .value(self.sidebar_alpha)
                            .default_value(60.0)
                            .step(1.0)
                            .width(150.0)
                            .on_change({
                                let this = this.clone();
                                move |v, _, cx| {
                                    this.update(cx, |g, cx| {
                                        g.sidebar_alpha = v;
                                        cx.notify();
                                    });
                                }
                            }),
                    )
                    .child(
                        div()
                            .w(px(34.0))
                            .text_size(px(12.0))
                            .text_color(c.muted)
                            .child(format!("{:.0} %", self.sidebar_alpha)),
                    )
                    .into_any_element(),
            ))
            .child(setting(
                "Accent",
                SwatchRow::new("accent", &t, accents)
                    .selected(Some(self.accent_ix))
                    .on_select({
                        let this = this.clone();
                        move |ix, _, cx| {
                            this.update(cx, |g, cx| {
                                g.accent_ix = ix;
                                cx.notify();
                            });
                        }
                    })
                    .into_any_element(),
            ));

        let popover = Popover::new("settings-pop", &t)
            .open(self.popover_open)
            .placement(Placement::BottomStart)
            .width(220.0)
            .on_dismiss({
                let this = this.clone();
                move |_, cx| {
                    this.update(cx, |g, cx| {
                        g.popover_open = false;
                        cx.notify();
                    });
                }
            })
            .trigger(
                Pill::new("pop-trigger", &t)
                    .icon(Icon::Layout)
                    .label("Layout")
                    .active(self.popover_open)
                    .on_click({
                        let this = this.clone();
                        move |_, _, cx| {
                            this.update(cx, |g, cx| {
                                g.popover_open = !g.popover_open;
                                cx.notify();
                            });
                        }
                    }),
            )
            .child(SectionLabel::new(&t, "Presets"))
            .children(
                ["Compact", "Comfortable", "Spacious"]
                    .into_iter()
                    .enumerate()
                    .map(|(i, label)| {
                        ListRow::new(("pop", i), &t)
                            .icon(Icon::Layout)
                            .title(label)
                            .selected(i == 1)
                            .on_click(|_, _, _| {})
                    }),
            );

        let col2 = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .w(px(380.0))
            .child(SectionLabel::new(
                &t,
                "SegmentedControl · Toggle · Slider · Swatch",
            ))
            .child(settings)
            .child(SectionLabel::new(
                &t,
                "Popover (physical origin, Esc / click outside)",
            ))
            .child(popover)
            // Reserve the room the open popover covers so the layout does not jump.
            .child(div().h(px(150.0)))
            .child(SectionLabel::new(&t, "Tooltip"))
            .child(Tooltip::bubble(
                &t,
                "Billable: 12.4M\nCache (reads): 84M\nestimated",
            ));

        // --- column 3: lists + icons -------------------------------------------------
        let sel = self.row_sel;
        let list = {
            let this = this.clone();
            VirtualList::new("rows", 10_000, ListRow::HEIGHT, move |range, _, _| {
                range
                    .map(|ix| {
                        let (title, sub, meta, st) = Gallery::row_data(ix);
                        let this = this.clone();
                        ListRow::new(("row", ix), &t)
                            .title(title)
                            .subtitle(sub)
                            .meta(meta)
                            .status(st)
                            .selected(ix == sel)
                            .on_click(move |_, _, cx| {
                                this.update(cx, |g, cx| {
                                    g.row_sel = ix;
                                    cx.notify();
                                });
                            })
                            .into_any_element()
                    })
                    .collect()
            })
            .track_scroll(self.scroll.clone())
            .h(px(ListRow::HEIGHT * 5.0))
        };
        let icon_grid =
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(px(8.0))
                .children(Icon::ALL.iter().map(|i| {
                    div()
                        .size(px(24.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon(*i, 16.0, c.text))
                }));
        let file_grid =
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(px(8.0))
                .children(FileIcon::ALL.iter().map(|f| {
                    div()
                        .size(px(24.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(file_icon(*f, 16.0, c.muted))
                }));
        let col3 = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .w(px(340.0))
            .child(SectionLabel::new(&t, "VirtualList · ListRow (10 000 rows)"))
            .child(Card::new(&t).p(px(6.0)).child(list))
            .child(SectionLabel::new(&t, "mk_icons · Icon::ALL"))
            .child(icon_grid)
            .child(SectionLabel::new(&t, "mk_icons · FileIcon::ALL"))
            .child(file_grid)
            .child(SectionLabel::new(&t, "Card"))
            .child(
                div().flex().flex_row().gap(px(8.0)).children(
                    [
                        ("surface_0", CardTone::Base),
                        ("surface_1", CardTone::Raised),
                        ("surface_2", CardTone::High),
                    ]
                    .into_iter()
                    .map(|(l, tone)| {
                        Card::new(&t)
                            .tone(tone, &t)
                            .w(px(120.0))
                            .h(px(56.0))
                            .items_center()
                            .justify_center()
                            .flex()
                            .text_size(px(12.0))
                            .text_color(c.muted)
                            .child(l)
                    }),
                ),
            );

        // --- column 4: inputs + keyboard focus -----------------------------------------------
        let col4 = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .w(px(340.0))
            .child(SectionLabel::new(
                &t,
                "TextField · focus, value, ellipsis, error",
            ))
            .child(self.name.clone())
            .child(self.long_path.clone())
            .child(self.invalid.clone())
            .child(self.secret.clone())
            .child(self.frozen.clone())
            .child(SectionLabel::new(&t, "TextArea"))
            .child(self.notes.clone())
            .child(SectionLabel::new(
                &t,
                "Select · max_w + ellipsis · >50 virtualized",
            ))
            .child(self.select.clone())
            .child(self.select_long.clone())
            .child(SectionLabel::new(&t, "Checkbox · RadioGroup"))
            .child(
                Checkbox::new("gal-ck", &t)
                    .label("Send diagnostics")
                    .checked(self.agreed)
                    .on_change({
                        let this = this.clone();
                        move |v, _, cx| {
                            this.update(cx, |g, cx| {
                                g.agreed = v;
                                cx.notify();
                            });
                        }
                    }),
            )
            .child(
                RadioGroup::new("gal-rg", &t, ["Compact", "Comfortable", "Spacious"])
                    .selected(Some(self.density))
                    .horizontal(true)
                    .on_change({
                        let this = this.clone();
                        move |ix, _, cx| {
                            this.update(cx, |g, cx| {
                                g.density = ix;
                                cx.notify();
                            });
                        }
                    }),
            )
            .child(SectionLabel::new(
                &t,
                "Keyboard focus (Tab) · 2 px accent ring",
            ))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(14.0))
                    .child(Button::tonal("f-btn", &t, "Button").on_click(|_, _, _| {}))
                    .child(IconButton::new("f-icon", &t, Icon::Settings).on_click(|_, _, _| {}))
                    .child(
                        Pill::new("f-pill", &t)
                            .label("Pill")
                            .active(true)
                            .on_click(|_, _, _| {}),
                    )
                    .child(Toggle::new("f-toggle", &t).on(true).on_change(|_, _, _| {}))
                    .child(
                        Button::tonal("f-off", &t, "focusable(false)")
                            .focusable(false)
                            .on_click(|_, _, _| {}),
                    ),
            );

        let radio_rows: Vec<_> = [
            ("Fast", "Small model, short answers"),
            ("Balanced", "The default"),
            ("Deep", "More reasoning, more tokens"),
        ]
        .into_iter()
        .enumerate()
        .map(|(ix, (title, sub))| {
            let this = this.clone();
            RadioRow::new("gal-radio", ix, 3, &t)
                .selected(Some(self.radio_row))
                .on_select(move |i, _, cx| {
                    this.update(cx, |g, cx| {
                        g.radio_row = i;
                        cx.notify();
                    });
                })
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(title)
                        .child(div().text_size(px(12.0)).text_color(c.muted).child(sub)),
                )
                .into_any_element()
        })
        .collect();
        let nav_pills: Vec<_> = [
            (Icon::Terminal, "Terminal"),
            (Icon::GitBranch, "Git"),
            (
                Icon::Files,
                "Files with a very, very long name that gets cut",
            ),
        ]
        .into_iter()
        .enumerate()
        .map(|(ix, (ic, label))| {
            let this = this.clone();
            Pill::new(format!("gal-nav-{ix}"), &t)
                .full_width(true)
                .icon(ic)
                .label(label)
                .active(self.nav_row == ix)
                .on_click(move |_, _, cx| {
                    this.update(cx, |g, cx| {
                        g.nav_row = ix;
                        cx.notify();
                    });
                })
                .into_any_element()
        })
        .collect();
        let col5 = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .w(px(300.0))
            .child(SectionLabel::new(
                &t,
                "TextField · set_invalid (border only)",
            ))
            .child(self.flagged.clone())
            .child(SectionLabel::new(
                &t,
                "SwatchRow · ring on white / near-background",
            ))
            .child(SwatchRow::new(
                "gal-swatch",
                &t,
                [
                    rgb(0x00AAFF),
                    rgb(0xFFFFFF),
                    rgb(0xF4F4F6),
                    rgb(0x1B1B1F),
                    rgb(0x000000),
                    rgb(0x7FCB8F),
                ],
            ))
            .child(SectionLabel::new(&t, "Rotation · derived chevrons"))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(4.0))
                    .child(IconButton::new("gal-rot-0", &t, Icon::ChevronDown))
                    .child(
                        IconButton::new("gal-rot-180", &t, Icon::ChevronDown)
                            .rotate(Rotation::Deg180),
                    )
                    .child(IconButton::new("gal-rot-r", &t, Icon::ChevronRight))
                    .child(
                        IconButton::new("gal-rot-l", &t, Icon::ChevronRight)
                            .rotate(Rotation::Deg180),
                    ),
            )
            .child(SectionLabel::new(&t, "Pill full_width · navigation list"))
            .child(div().flex().flex_col().gap(px(2.0)).children(nav_pills))
            .child(SectionLabel::new(
                &t,
                "RadioRow · one tab stop, arrows, Space",
            ))
            .child(div().flex().flex_col().gap(px(4.0)).children(radio_rows))
            .child(SectionLabel::new(&t, "FocusCard"))
            .child(
                FocusCard::new("gal-fc", &t)
                    .on_click(|_, _, _| {})
                    .child("Focusable card: Tab + Enter / Space"),
            )
            .child(SectionLabel::new(&t, "EmptyState"))
            .child(
                Card::new(&t).child(
                    EmptyState::new(&t, "No changes")
                        .icon(Icon::GitBranch)
                        .body("The working tree is clean.")
                        .action(Button::tonal("gal-es", &t, "Refresh").on_click(|_, _, _| {})),
                ),
            );

        div()
            .size_full()
            .bg(c.bg)
            .text_color(c.text)
            .font_family(t.typography.ui_family)
            .p(px(24.0))
            .flex()
            .flex_col()
            .gap(px(20.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(12.0))
                    .child(icon(Icon::Layout, 24.0, c.accent))
                    .child(
                        div()
                            .text_size(px(15.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .child("motion-kit-gpui · mk_ui"),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(c.muted)
                            .child(format!("{:?}", t.mode)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(28.0))
                    .child(col1)
                    .child(col2)
                    .child(col3)
                    .child(col4)
                    .child(col5),
            )
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = if args.iter().any(|a| a == "light") {
        Mode::Light
    } else if args.iter().any(|a| a == "oled") {
        Mode::Oled
    } else {
        Mode::Dark
    };
    let open = !args.iter().any(|a| a == "--closed");
    let rings = args.iter().any(|a| a == "--rings");
    let select_open = args.iter().any(|a| a == "--select-open");

    Application::new()
        .with_assets(Assets)
        .run(move |cx: &mut App| {
            if let Err(e) = cx.text_system().add_fonts(mk_theme::fonts::embedded()) {
                eprintln!("fonts: {e}");
            }
            cx.on_window_closed(|cx| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            mk_ui::init(cx);
            if rings {
                // The ring shows after keyboard focus; forcing it lets a screenshot show it without input.
                mk_ui::debug_force_focus_ring(&[
                    "f-btn",
                    "f-icon",
                    "f-pill",
                    "f-toggle",
                    "gal-ck",
                    "gal-rg-1",
                    "gal-fc",
                    "gal-radio-1",
                    "gal-select-trigger",
                    "b1",
                    "rail2",
                    "crumb",
                    "alpha",
                ]);
            }
            let bounds = Bounds::centered(None, size(px(1960.0), px(1000.0)), cx);
            let opened = cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    ..Default::default()
                },
                |_, cx| cx.new(|cx| Gallery::new(mode, open, cx)),
            );
            let Ok(handle) = opened else { return };
            let _ = handle.update(cx, |g, window, cx| {
                if rings {
                    g.name.read(cx).focus(window);
                }
                if select_open {
                    g.select.update(cx, |s, cx| s.open(cx));
                }
            });
            cx.activate(true);
        });
}
