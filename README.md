# motion-kit-gpui

Componentes de interfaz para [gpui](https://gpui.rs) (el framework de Zed) con la línea de diseño
**motion-kit**: zonas separadas por tono y no por líneas, tarjetas que flotan, estado activo como píldora
gris, un acento azul como señal y otro azul como acción, y pixel art como detalle (no como ruido).

Salió de [Selachi](https://github.com/YewdielMartinez/Selachi), un terminal para agentes de IA hecho en
Rust, y se mantiene como biblioteca aparte para que cualquier app gpui pueda usarla.

Solo Windows de momento: es donde se prueba y donde corre el parche de gpui (ver más abajo).

## Qué incluye

| Crate | Qué es |
|---|---|
| [`mk_theme`](crates/mk_theme) | Tokens de diseño: colores oscuro / claro / OLED, derivación del acento (`accent` y `accent_strong`), tipografía DM Sans + Geist Mono (fuentes incluidas, licencia OFL), radios, espaciado de 4 px y curvas de movimiento. |
| [`mk_icons`](crates/mk_icons) | 52 iconos pixel art de 16×16 (SVG de `<rect>` con `crispEdges`) más 15 iconos de tipo de archivo, el `enum Icon` / `FileIcon` y un `AssetSource` embebido. Un test verifica las reglas de los SVG. |
| [`mk_ui`](crates/mk_ui) | Componentes: botones (`Button`, `ActionButton`, `IconButton`, `GhostButton`), `Pill`, `TextField` / `TextArea` (IME, portapapeles), `Select`, `Checkbox`, `RadioGroup`, `Toggle`, `Slider`, `SegmentedControl`, `Popover`, `Tooltip`, `VirtualList`, `ListRow`, `SettingRow`, `Card`, `DitherMeter`, `Spinner`, `EmptyState`, `DropZone`, texto seleccionable, anillo de foco de teclado y una sonda de auditoría de maquetación. Feature `test-support` con ayudantes de test. |
| [`mk_panels`](crates/mk_panels) | El contrato de paneles: `PanelProvider` (una vista que puede vivir en cualquier zona), `TabModel` / `TabHandle` (una pestaña que se pinta como píldora o como fila de sidebar) y `PanelRegistry`. |
| [`examples/gallery`](examples/gallery) | `mk-gallery`: la app para explorar tokens, iconos, componentes y paneles (ver [Galería](#galería)). |

## Instalación

La biblioteca usa un **fork parcheado de gpui 0.2.2** (reloj de frames bajo demanda para 0 % de CPU en
reposo, texturas de paths perezosas y una medición de texto correcta en filas flex; detalles en
[`vendor/gpui/GPUI_PATCH.md`](vendor/gpui/GPUI_PATCH.md)). Un `[patch]` no se hereda de las dependencias, así que
tu app tiene que declararlo. Cargo encuentra el paquete `gpui` dentro del repo:

```toml
[dependencies]
gpui = "0.2.2"
mk_theme = { git = "https://github.com/YewdielMartinez/motion-kit-gpui" }
mk_icons = { git = "https://github.com/YewdielMartinez/motion-kit-gpui" }
mk_ui = { git = "https://github.com/YewdielMartinez/motion-kit-gpui" }
mk_panels = { git = "https://github.com/YewdielMartinez/motion-kit-gpui" }   # opcional

[patch.crates-io]
gpui = { git = "https://github.com/YewdielMartinez/motion-kit-gpui" }
```

Conviene fijar una revisión (`rev = "..."`) en las cuatro dependencias y en el parche para que todas apunten
al mismo commit. Para tests de tus vistas: `mk_ui = { git = "...", features = ["test-support"] }` en
`[dev-dependencies]`.

Desarrollando la biblioteca y una app a la vez, apunta a tu copia local con un
`.cargo/config.toml` (no se sube al repo de la app):

```toml
[patch."https://github.com/YewdielMartinez/motion-kit-gpui"]
mk_theme = { path = "../motion-kit-gpui/crates/mk_theme" }
mk_icons = { path = "../motion-kit-gpui/crates/mk_icons" }
mk_ui = { path = "../motion-kit-gpui/crates/mk_ui" }
mk_panels = { path = "../motion-kit-gpui/crates/mk_panels" }

[patch.crates-io]
gpui = { path = "../motion-kit-gpui/vendor/gpui" }
```

## Ejemplo rápido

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
        mk_ui::init(cx);                                              // Tab / Shift+Tab, teclas de los campos
        let bounds = Bounds::centered(None, size(px(420.0), px(240.0)), cx);
        cx.open_window(
            WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), ..Default::default() },
            |_, cx| cx.new(|_| Hello { theme: Theme::dark(), clicks: 0 }),
        ).ok();
        cx.activate(true);
    });
}
```

Todo componente recibe un `&Theme`, no guarda estado propio (quien lo usa conserva el valor y vuelve a
pintar desde los callbacks) y es una parada de `Tab` con anillo de foco solo para teclado.
`Theme::dark()`, `Theme::light()` y `Theme::oled()` dan los tres modos; `theme.with_accent(0x7FCB8F)` cambia el
acento y deriva `accent_strong` (el color del botón de acción) con contraste ≥ 4,5:1 con texto blanco.

Los textos por defecto de los componentes son neutrales (inglés, o ninguno): lo que ve el usuario siempre se
pasa por parámetro (`Select::placeholder`, `EmptyState::new(title)`, `format_elapsed_with(secs, "ahora")`...).

## La línea de diseño (motion-kit)

1. **Sin líneas divisorias.** Las zonas se separan por tono (`bg` → `surface_0..4`), nunca por bordes. Única
   excepción: `outline_soft` de 1 px en superficies flotantes (popovers).
2. **Todo lo que contiene contenido es una tarjeta redondeada que flota.**
3. **El acento `#00AAFF` es señal** (foco, progreso, medidores, estados); **`#005EEB` es acción**: como máximo
   un `ActionButton` por vista, y nunca como color de texto sobre oscuro.
4. **Estado activo = píldora gris** (`surface_3`, radio 10), no una línea de color.
5. **Tipografía:** DM Sans para la UI (11 / 12 / 13 / 14 / 15), Geist Mono para código. Espaciado en múltiplos de 4 px.
6. **Pixel art como acento:** iconos de 16×16 en rejilla de 1 px sin antialias, medidores con dither.
7. **Movimiento solo en hover / press** (120 ms, escala 0,97 al pulsar). Nada animado en reposo: 0 % de CPU.

## Galería

`mk-gallery` es la app para explorar el kit: tokens, iconos, cada componente con todas sus variantes y
estados en vivo, y una demo de `mk_panels`. Cada ejemplo trae su fragmento de código (copiable); los
fragmentos salen de [`examples/gallery/src/snippets.rs`](examples/gallery/src/snippets.rs), que compila con la
crate, así que no pueden quedarse desfasados respecto a la API.

```powershell
cargo run -p mk-gallery --release
cargo run -p mk-gallery --release -- --page select --theme oled --open
```

| Opción | Qué hace |
|---|---|
| `--page <id>` | Página inicial: `colores`, `tipografia`, `espaciado`, `radios`, `movimiento`, `iconos`, `button`, `action-button`, `pill`, `icon-button`, `segmented-control`, `toggle`, `slider`, `swatch`, `checkbox`, `select`, `text-field`, `tooltip`, `popover`, `list`, `setting-row`, `card`, `meter`, `status`, `empty-state`, `drop-zone`, `focus-card`, `selectable-text`, `paneles`. |
| `--theme <light\|dark\|oled>` | Modo inicial (también se cambia en la cabecera). |
| `--lang <es\|en>` | Idioma de los textos de la galería. |
| `--accent <#RRGGBB>` | Acento inicial (`Theme::with_accent`). |
| `--size <AnchoxAlto>` | Tamaño de la ventana en px lógicos (mínimo 720×480). |
| `--open` | Abre el desplegable / popover de la página o enfoca su primer campo, para capturas. |

Teclado: `Tab` / `Mayús+Tab` recorren todos los controles, `Alt+↑` / `Alt+↓` cambian de página y `Ctrl+B`
muestra la barra lateral cuando la ventana es estrecha (menos de 960 px). Los anillos de foco de las
columnas «Foco de teclado» están forzados para que se vean sin pulsar nada. En reposo no se anima nada: las
demos de movimiento son animaciones de una sola vez; solo `StatusGlyph::Working` y `Spinner` se mueven, y solo
en su página.

`scripts/shot.ps1` abre un exe, espera y guarda su ventana en un PNG con `PrintWindow` (funciona con la
ventana tapada y no envía ninguna entrada):

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/shot.ps1 `
  -Exe target/release/mk-gallery.exe -Out shots/select.png -ExeArgs "--page,select,--theme,oled,--open"
```

| Colores · claro | Iconos · oscuro |
|---|---|
| ![Colores](docs/screenshots/gallery-colores-light.png) | ![Iconos](docs/screenshots/gallery-iconos-dark.png) |
| **Button · oscuro** | **TextField · claro** |
| ![Button](docs/screenshots/gallery-button-dark.png) | ![TextField](docs/screenshots/gallery-text-field-light.png) |
| **Select · OLED** | **Paneles · oscuro** |
| ![Select](docs/screenshots/gallery-select-oled.png) | ![Paneles](docs/screenshots/gallery-paneles-dark.png) |

Las capturas de las seis páginas en los tres modos están en [`docs/screenshots`](docs/screenshots).

Cada etiqueta `v*` genera un release **en borrador** con `mk-gallery.exe` y su `.sha256`
([`.github/workflows/release.yml`](.github/workflows/release.yml)); publicarlo es un paso manual.

## Documentación

| Documento | Para qué |
|---|---|
| [AGENTS.md](AGENTS.md) | Punto de entrada para agentes y colaboradores: estado, reglas, comandos y decisiones de diseño |
| [docs/arquitectura.md](docs/arquitectura.md) | Cómo está hecha la librería por dentro (capas, temas, iconos, movimiento, paneles, galería, gpui parcheado) |
| [docs/guia-de-componentes.md](docs/guia-de-componentes.md) | Receta para crear o portar un componente, con lista de control |
| [docs/teoria-de-diseno.md](docs/teoria-de-diseno.md) | La teoría de diseño del motion-kit web trasladada a GPUI, token por token, y las microinteracciones |
| [docs/inventario-componentes.md](docs/inventario-componentes.md) | Las piezas del motion-kit web y si se portan, se adaptan o no aplican |
| [docs/plan-de-port.md](docs/plan-de-port.md) | Plan por lotes, trabajo en paralelo y criterios de aceptación |
| [docs/referencia-gpui-kit.md](docs/referencia-gpui-kit.md) | Qué lógica de longbridge/gpui-kit conviene adaptar |

## Desarrollo

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Las reglas de lint están en `[workspace.lints]` (`unwrap_used` / `expect_used` en aviso, salvo en tests). La CI
(`.github/workflows/ci.yml`) corre lo mismo en `windows-latest`. Linux y macOS no están en la CI: gpui necesita
paquetes del sistema (Wayland / X11 / xkbcommon, Metal) que no se han verificado con este fork, y el parche solo
toca el backend de Windows.

## Licencias

- Código de la biblioteca: [MIT](LICENSE), © 2026 YewdielMartinez.
- `vendor/gpui`: Apache-2.0, © Zed Industries ([LICENSE-APACHE](vendor/gpui/LICENSE-APACHE)), con el parche descrito en
  `vendor/gpui/GPUI_PATCH.md`.
- Fuentes DM Sans y Geist Mono: SIL Open Font License 1.1; los textos de licencia van junto a los archivos en
  [`crates/mk_theme/assets/fonts`](crates/mk_theme/assets/fonts) y deben acompañar cualquier redistribución.
- Los iconos son del propio proyecto (MIT).
