//! mk-gallery: the storybook of motion-kit-gpui (tokens, icons, every component, a panels demo).
//!
//! ```text
//! cargo run -p mk-gallery --release -- [--page <id>] [--theme light|dark|oled] [--lang es|en]
//!                                      [--accent #RRGGBB] [--size 1440x900] [--open]
//! ```
//!
//! `--page` takes the ids of the registry (`pages/registry.rs`) (`colores`, `iconos`, `button`, `text-field`,
//! `select`, `paneles`...); `--open` opens the page's overlay (select list, popover) and focuses
//! the first text field, for captures without synthetic input. Keyboard: Tab / Shift+Tab move
//! between controls, Alt+Up / Alt+Down change page, Ctrl+B shows the sidebar on narrow windows.

mod app;
mod code;
mod i18n;
mod nav;
mod pages;
mod snippets;

use gpui::{App, Application, Bounds, WindowBounds, WindowOptions, prelude::*, px, size};
use mk_theme::{Mode, parse_hex};

use crate::app::{Gallery, Options};
use crate::i18n::Lang;
use crate::nav::Page;

const USAGE: &str = "mk-gallery [--page <id>] [--theme light|dark|oled] [--lang es|en] \
[--accent #RRGGBB] [--size WxH] [--open]";

struct Cli {
    opts: Options,
    size: (f32, f32),
}

fn parse(args: &[String]) -> Result<Cli, String> {
    let mut opts = Options {
        page: Page::FIRST,
        mode: Mode::Dark,
        lang: Lang::Es,
        accent: 0x00AAFF,
        open: false,
    };
    let mut size = (1440.0, 900.0);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = |name: &str| {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{name} needs a value"))
        };
        match a.as_str() {
            "--page" => {
                let v = value("--page")?;
                opts.page = Page::from_id(&v).ok_or_else(|| {
                    let ids: Vec<_> = Page::all().map(|p| p.id()).collect();
                    format!("unknown page `{v}`; pages: {}", ids.join(", "))
                })?;
            }
            "--theme" => {
                opts.mode = match value("--theme")?.to_ascii_lowercase().as_str() {
                    "light" | "claro" => Mode::Light,
                    "dark" | "oscuro" => Mode::Dark,
                    "oled" => Mode::Oled,
                    other => return Err(format!("unknown theme `{other}` (light, dark, oled)")),
                };
            }
            "--lang" => {
                let v = value("--lang")?;
                opts.lang = Lang::parse(&v).ok_or(format!("unknown language `{v}` (es, en)"))?;
            }
            "--accent" => {
                let v = value("--accent")?;
                opts.accent = parse_hex(&v).ok_or(format!("bad accent `{v}` (#RRGGBB)"))?;
            }
            "--size" => {
                let v = value("--size")?;
                let (w, h) = v
                    .split_once(['x', 'X'])
                    .and_then(|(w, h)| Some((w.parse::<f32>().ok()?, h.parse::<f32>().ok()?)))
                    .ok_or(format!("bad size `{v}` (WxH)"))?;
                size = (w.max(720.0), h.max(480.0));
            }
            "--open" => opts.open = true,
            "-h" | "--help" => return Err(USAGE.to_string()),
            other => return Err(format!("unknown argument `{other}`\n{USAGE}")),
        }
    }
    Ok(Cli { opts, size })
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cli = match parse(&args) {
        Ok(c) => c,
        Err(msg) => {
            eprintln!("{msg}");
            std::process::exit(2);
        }
    };

    Application::new()
        .with_assets(mk_icons::Assets)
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
            app::bind_keys(cx);
            pages::panels::register(cx);
            // Every "keyboard focus" example shows its ring without input.
            mk_ui::debug_force_focus_ring(pages::FORCED_RINGS);

            let (w, h) = cli.size;
            let bounds = Bounds::centered(None, size(px(w), px(h)), cx);
            let opts = cli.opts.clone();
            let opened = cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_min_size: Some(size(px(720.0), px(480.0))),
                    ..Default::default()
                },
                |window, cx| cx.new(|cx| Gallery::new(&opts, window, cx)),
            );
            let Ok(handle) = opened else { return };
            if cli.opts.open {
                let _ = handle.update(cx, |g, window, cx| g.open_overlay(window, cx));
            }
            cx.activate(true);
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &str) -> Vec<String> {
        s.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn parses_capture_flags() {
        let cli = parse(&args(
            "--page select --theme oled --lang en --open --size 800x600",
        ))
        .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(Some(cli.opts.page), Page::from_id("select"));
        assert_eq!(cli.opts.mode, Mode::Oled);
        assert_eq!(cli.opts.lang, Lang::En);
        assert!(cli.opts.open);
        assert_eq!(cli.size, (800.0, 600.0));
    }

    #[test]
    fn rejects_unknown_values() {
        assert!(parse(&args("--page nope")).is_err());
        assert!(parse(&args("--theme blue")).is_err());
        assert!(parse(&args("--page")).is_err());
        assert!(parse(&args("--wat")).is_err());
        // Sizes are clamped to the minimum window.
        let cli = parse(&args("--size 300x200")).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(cli.size, (720.0, 480.0));
    }
}
