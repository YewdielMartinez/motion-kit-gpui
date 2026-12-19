<div align="center">

<img src="assets/logo/dark/128x128.png" alt="motion-kit-gpui logo" width="96" height="96">

# motion-kit-gpui

**Desktop UI components for [GPUI](https://gpui.rs) (Zed's framework) with the motion-kit design line.**

[![CI](https://github.com/YewdielMartinez/motion-kit-gpui/actions/workflows/ci.yml/badge.svg)](https://github.com/YewdielMartinez/motion-kit-gpui/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/YewdielMartinez/motion-kit-gpui?include_prereleases&label=gallery)](https://github.com/YewdielMartinez/motion-kit-gpui/releases/latest)
![Platform](https://img.shields.io/badge/platform-Windows-0078D6)
![Rust + GPUI](https://img.shields.io/badge/Rust-GPUI%200.2.2-orange)
[![License: MIT](https://img.shields.io/badge/license-MIT-green)](LICENSE)

[Screenshots](#screenshots) · [What's inside](#whats-inside) · [Install](#install) · [Quick example](#quick-example) · [Design line](#the-design-line) · [Gallery](#gallery) · [Development](#development)

</div>

---

Zones separated by tone instead of lines, floating rounded cards, a grey pill for the active state, one blue
accent as a signal and another blue for the main action, and pixel art as a detail rather than noise.

The kit grew out of [Selachi](https://github.com/YewdielMartinez/Selachi), a terminal for AI agents written in
Rust, and is now the shared base of [Dronte](https://github.com/YewdielMartinez/Dronte) too: every new widget or
icon those apps need lands here first, so they all keep the same look and behaviour.

Windows only for now: that is where it is tested and where the GPUI patch runs (see [Install](#install)).

## Screenshots

| Colors · light | Icons · dark |
|---|---|
| ![Colors](docs/screenshots/gallery-colores-light.png) | ![Icons](docs/screenshots/gallery-iconos-dark.png) |
| **Button · dark** | **TextField · light** |
| ![Button](docs/screenshots/gallery-button-dark.png) | ![TextField](docs/screenshots/gallery-text-field-light.png) |
| **Select · OLED** | **Panels · dark** |
| ![Select](docs/screenshots/gallery-select-oled.png) | ![Panels](docs/screenshots/gallery-paneles-dark.png) |

More pages in all three modes live in [`docs/screenshots`](docs/screenshots).

## What's inside

| Crate | What it is |
|---|---|
| [`mk_theme`](crates/mk_theme) | Design tokens: dark / light / OLED palettes, accent derivation (`accent` and `accent_strong`), DM Sans + Geist Mono (bundled, OFL), radii, 4 px spacing and motion curves. |
| [`mk_icons`](crates/mk_icons) | Two icon sets with the same names: 110 pixel-art icons (16×16 `<rect>` SVGs with `crispEdges`) and 95 stroke icons, plus file-type icons, the `Icon` / `FileIcon` enums and an embedded `AssetSource`. A test checks every SVG against the rules. |
| [`mk_ui`](crates/mk_ui) | 90+ components (see below), keyboard focus ring, a layout audit probe and a `test-support` feature with test helpers. |
| [`mk_panels`](crates/mk_panels) | The panel contract: `PanelProvider` (a view that can live in any zone), `TabModel` / `TabHandle` (a tab drawn as a pill or a sidebar row) and `PanelRegistry`. |
| [`examples/gallery`](examples/gallery) | `mk-gallery`, the app to browse tokens, icons, components and panels (see [Gallery](#gallery)). |

**Components in `mk_ui`, by group:**

- **Buttons:** `Button`, `ActionButton`, `IconButton`, `GhostButton`, `PillButton`, `BadgeButton`, `CopyButton`, `HoldButton`, `LoadingButton`, `LikeButton`, `SlideConfirm`.
- **Inputs:** `TextField` / `TextArea` (IME, clipboard), `PasswordField`, `NumberStepper`, `TimeField`, `SegmentField`, `Select`, `MultiSelect`, `TagInput`, `Checkbox`, `RadioGroup`, `RadioCards`, `Toggle`, `Slider`, `BarSlider`, `BidirectionalSlider`, `SegmentedControl`, `StarRating`, `RatingScale`.
- **Color and dates:** `ColorPicker`, `ColorArea`, `ColorSlider`, `ColorField`, `ThemePicker`, `Calendar`, `RangeCalendar`, `DateRangePicker`.
- **Overlays:** `Dialog`, `Drawer`, `Popover`, `Tooltip`, `HoverCard`, `Menu`, `ContextMenu`, `DrilldownMenu`, `CommandPalette`, `Toast` / `ToastManager`, `NotificationStack`, `NotificationBell`.
- **Navigation and layout:** `Breadcrumb`, `Pagination`, `PageDots`, `Steps`, `Toolbar`, `SplitView`, `Resizable`, `ScrollArea`, `Disclosure`, `SectionHeader`, `SidebarToggle`, `TreeView`, `FileExplorer`, `BranchNav`.
- **Data:** `VirtualList`, `ListRow`, `DataTable`, `JsonViewer`, `CodeBlock`, `Timeline`, `ActivityFeed`, `UndoHistory`, `Chart`, `Sparkline`, `Heatmap`, `StatCard`, `RadialMeter`, `DitherMeter`, `Progress`.
- **Feedback:** `Badge`, `Chip`, `Pill`, `Spinner`, `StatusGlyph`, `Skeleton`, `EmptyState`, `SaveStatus`, `AnimatedCheck`, `FadeIn`, `AsyncState`.
- **Chat and voice:** chat bubbles and background, `Attachments`, `AgentDots`, `AiMascot`, `VoiceAura`, `VoiceMessageBubble`, `WaveformPlayer`.

## Install

The library uses a **patched fork of gpui 0.2.2**: an on-demand frame clock for 0 % idle CPU, lazy path
textures and correct text measuring in flex rows (details in
[`vendor/gpui/GPUI_PATCH.md`](vendor/gpui/GPUI_PATCH.md)). A `[patch]` is not inherited from dependencies, so
your app has to declare it. Cargo finds the `gpui` package inside this repo:

```toml
[dependencies]
gpui = "0.2.2"
mk_theme = { git = "https://github.com/YewdielMartinez/motion-kit-gpui" }
mk_icons = { git = "https://github.com/YewdielMartinez/motion-kit-gpui" }
mk_ui = { git = "https://github.com/YewdielMartinez/motion-kit-gpui" }
mk_panels = { git = "https://github.com/YewdielMartinez/motion-kit-gpui" }   # optional

[patch.crates-io]
gpui = { git = "https://github.com/YewdielMartinez/motion-kit-gpui" }
```

Pin a revision (`rev = "..."`) on the four dependencies and on the patch so they all point at the same commit.
For view tests: `mk_ui = { git = "...", features = ["test-support"] }` in `[dev-dependencies]`.

When working on the library and an app at the same time, point at your local copy with a
`.cargo/config.toml` in the app (do not commit it):

```toml
[patch."https://github.com/YewdielMartinez/motion-kit-gpui"]
mk_theme = { path = "../motion-kit-gpui/crates/mk_theme" }
mk_icons = { path = "../motion-kit-gpui/crates/mk_icons" }
mk_ui = { path = "../motion-kit-gpui/crates/mk_ui" }
mk_panels = { path = "../motion-kit-gpui/crates/mk_panels" }

[patch.crates-io]
gpui = { path = "../motion-kit-gpui/vendor/gpui" }
```

## Quick example

```rust
use gpui::{App, Application, Bounds, Context, IntoElement, Render, Window, WindowBounds,
           WindowOptions, div, prelude::*, px, size};
use mk_icons::Icon;
use mk_theme::Theme;
use mk_ui::{Button, Pill, SectionLabel};

struct Hello { theme: Theme, clicks: usize }

impl Render for Hello {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let this = cx.entity();
        div()
            .size_full()
            .bg(t.colors.bg)
            .text_color(t.colors.text)
            .font_family(t.typography.ui_family)
            .p(px(24.0))
            .flex().flex_col().gap(px(12.0))
            .child(SectionLabel::new(&t, "Hello"))
            .child(Pill::new("tab", &t).icon(Icon::Terminal).label("main").active(true))
            .child(Button::action("go", &t, format!("Clicked {}", self.clicks)).on_click(
                move |_, _, cx| this.update(cx, |h, cx| { h.clicks += 1; cx.notify(); }),
            ))
    }
}

fn main() {
    Application::new().with_assets(mk_icons::Assets).run(|cx: &mut App| {
        cx.text_system().add_fonts(mk_theme::fonts::embedded()).ok(); // DM Sans + Geist Mono
        mk_ui::init(cx);                                              // Tab / Shift+Tab, field keys
        let bounds = Bounds::centered(None, size(px(420.0), px(240.0)), cx);
        cx.open_window(
            WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), ..Default::default() },
            |_, cx| cx.new(|_| Hello { theme: Theme::dark(), clicks: 0 }),
        ).ok();
        cx.activate(true);
    });
}
```

Every component takes a `&Theme` and keeps no state of its own: the caller owns the value and repaints from the
callbacks. Every component is a `Tab` stop with a keyboard-only focus ring.
`Theme::dark()`, `Theme::light()` and `Theme::oled()` give the three modes; `theme.with_accent(0x7FCB8F)` changes
the accent and derives `accent_strong` (the action button color) with ≥ 4.5:1 contrast against white text.

Default component strings are neutral (English, or none): anything the user sees is passed in
(`Select::placeholder`, `EmptyState::new(title)`, `format_elapsed_with(secs, "now")`...).

## The design line

1. **No divider lines.** Zones are separated by tone (`bg` → `surface_0..4`), never by borders. The one exception
   is a 1 px `outline_soft` on floating surfaces (popovers).
2. **Anything that holds content is a floating rounded card.**
3. **Accent `#00AAFF` is a signal** (focus, progress, meters, states); **`#005EEB` is action**: at most one
   `ActionButton` per view, and never as text color on dark.
4. **Active state = grey pill** (`surface_3`, radius 10), not a colored line.
5. **Type:** DM Sans for UI (11 / 12 / 13 / 14 / 15), Geist Mono for code. Spacing in multiples of 4 px.
6. **Pixel art as an accent:** 16×16 icons on a 1 px grid without antialiasing, dithered meters. The app icons
   (Selachi's shark, Dronte's dodo, this kit's hummingbird) use the same vertical-bar style.
7. **Motion only on hover / press** (120 ms, 0.97 scale on press). Nothing animates at rest: 0 % CPU.

## Gallery

`mk-gallery` lets you browse the kit: tokens, both icon sets, every component with all its variants and states
live, and an `mk_panels` demo. Each example ships its code snippet (copyable); snippets live in
[`examples/gallery/src/snippets`](examples/gallery/src/snippets) and compile with the crate, so they cannot drift
from the API.

A prebuilt `mk-gallery.exe` is attached to each [release](https://github.com/YewdielMartinez/motion-kit-gpui/releases).
To run it from source:

```powershell
cargo run -p mk-gallery --release
cargo run -p mk-gallery --release -- --page select --theme oled --open
```

| Option | What it does |
|---|---|
| `--page <id>` | Start page, e.g. `colores`, `iconos`, `button`, `select`, `dialog`, `paneles` (over 100 pages; `--help` lists the options). |
| `--theme <light\|dark\|oled>` | Start mode (also switchable from the header). |
| `--lang <es\|en>` | Gallery text language. |
| `--accent <#RRGGBB>` | Start accent (`Theme::with_accent`). |
| `--size <WxH>` | Window size in logical px (minimum 720×480). |
| `--open` | Opens the page's dropdown / popover or focuses its first field, for screenshots. |

Keyboard: `Tab` / `Shift+Tab` go through every control, `Alt+↑` / `Alt+↓` change page and `Ctrl+B` shows the
sidebar when the window is narrow (under 960 px).

`scripts/shot.ps1` launches an exe, waits and saves its window to a PNG with `PrintWindow` (works with the window
covered and sends no input):

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/shot.ps1 `
  -Exe target/release/mk-gallery.exe -Out shots/select.png -ExeArgs "--page,select,--theme,oled,--open"
```

Each `v*` tag builds a **draft** release with `mk-gallery.exe` and its `.sha256`
([`.github/workflows/release.yml`](.github/workflows/release.yml)); publishing it is a manual step.

## Documentation

The design and architecture docs are written in Spanish.

| Document | What for |
|---|---|
| [AGENTS.md](AGENTS.md) | Entry point for agents and contributors: state, rules, commands and design decisions |
| [docs/arquitectura.md](docs/arquitectura.md) | How the library is built (layers, themes, icons, motion, panels, gallery, patched gpui) |
| [docs/guia-de-componentes.md](docs/guia-de-componentes.md) | Recipe and checklist to create or port a component |
| [docs/teoria-de-diseno.md](docs/teoria-de-diseno.md) | The web motion-kit design theory mapped to GPUI, token by token, plus micro-interactions |
| [docs/inventario-componentes.md](docs/inventario-componentes.md) | Pieces of the web motion-kit and whether they are ported, adapted or not applicable |
| [docs/plan-de-port.md](docs/plan-de-port.md) | Port plan in batches, parallel work and acceptance criteria |
| [docs/referencia-gpui-kit.md](docs/referencia-gpui-kit.md) | Which logic from longbridge/gpui-kit is worth adapting |
| [CHANGELOG.md](CHANGELOG.md) | Changes per version |

## Development

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Lint rules live in `[workspace.lints]` (`unwrap_used` / `expect_used` warn, except in tests). CI
([`.github/workflows/ci.yml`](.github/workflows/ci.yml)) runs the same on `windows-latest`. Linux and macOS are not
in CI: gpui needs system packages (Wayland / X11 / xkbcommon, Metal) that have not been verified with this fork,
and the patch only touches the Windows backend.

## Related projects

- [Selachi](https://github.com/YewdielMartinez/Selachi): terminal for AI agents, where the kit was born.
- [Dronte](https://github.com/YewdielMartinez/Dronte): HeidiSQL-style database manager built on the kit.

## License

- Library code: [MIT](LICENSE), © 2026 YewdielMartinez.
- `vendor/gpui`: Apache-2.0, © Zed Industries ([LICENSE-APACHE](vendor/gpui/LICENSE-APACHE)), with the patch
  described in `vendor/gpui/GPUI_PATCH.md`.
- DM Sans and Geist Mono fonts: SIL Open Font License 1.1; the license texts sit next to the files in
  [`crates/mk_theme/assets/fonts`](crates/mk_theme/assets/fonts) and must ship with any redistribution.
- Icons and logo belong to the project (MIT).
