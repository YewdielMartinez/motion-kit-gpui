# Changelog

Formato basado en [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/). El proyecto sigue
[SemVer](https://semver.org/lang/es/); mientras la versión sea 0.x, la API puede cambiar entre menores.

## [Sin publicar]

### Añadido
- `mk_ui::motion` (lote 1, capa de movimiento): `Tween`, `SpringValue`, `Stagger`, `press_squash`, `shake`, `ring_pulse`,
  `enter` / `exit`, `collapse`, `RollingText`, `TweenNumber`, `SlideIndicator` (`SWATCH` y `DOCK_PILL`), `Morph`, `Burst`,
  `DrawPath` y `Confetti`, con movimiento reducido (`set_motion_preference`) y 0 frames en reposo. La API pública es una
  lista cerrada (`pub use` uno a uno; ayudantes en `motion/internal.rs`) y los elementos principales se reexportan en
  la raíz de `mk_ui`. La página Movimiento de la galería tiene una demo en vivo de cada primitiva, un interruptor de
  movimiento reducido y fragmentos que compilan.
- `mk-gallery` (`examples/gallery`): la galería pasa a ser una app de exploración tipo storybook. Barra lateral
  con Fundamentos (colores copiables, tipografía, espaciado, radios, movimiento con demos de las curvas),
  Iconos (búsqueda, clic para copiar `Icon::Nombre`), una página por componente con todas sus variantes y
  estados, y una demo de `mk_panels` con zonas y pestañas. Cabecera con ES / EN, tema Claro / Oscuro / OLED y
  acento (presets o hex propio) en vivo; responsive hasta 720 px y navegable con teclado. Los fragmentos de
  código se extraen de `snippets.rs`, que compila con la crate, así que siempre coinciden con la API.
  Opciones `--page`, `--theme`, `--lang`, `--accent`, `--size` y `--open` para capturas.
- `release.yml`: con una etiqueta `v*` compila `mk-gallery.exe` en `windows-latest` y lo adjunta (con su SHA256)
  a un release en borrador.

## [0.1.0] - 2026-11-30

Primera versión: extracción de la UI reutilizable de Selachi.

### Añadido
- `mk_theme`: tokens oscuro / claro / OLED, derivación del acento (`accent_strong` y sus variantes de hover,
  press y degradado), tipografía DM Sans + Geist Mono con las fuentes embebidas (`fonts::embedded()`), radios,
  espaciado de 4 px y curvas de movimiento.
- `mk_icons`: 52 iconos pixel art 16×16 y 15 de tipo de archivo, `Icon`, `FileIcon`, `Rotation`, `icon_at` y el
  `AssetSource` embebido `Assets`; tests de las reglas de los SVG.
- `mk_ui`: botones, `Pill`, campos de texto, `Select`, `Checkbox`, `RadioGroup`, `Toggle`, `Slider`,
  `SegmentedControl`, `Popover`, `Tooltip`, listas, filas de ajustes, `Card`, `DitherMeter`, `Spinner`,
  `EmptyState`, `DropZone`, texto seleccionable, foco de teclado, `layout_probe` / `layout_audit` y la feature
  `test-support` (`mk_ui::testing`).
- `mk_panels`: `PanelProvider`, `PanelRegistry`, `TabModel`, `TabHandle`, `TabInfo`, `PanelId`.
- `examples/gallery`: galería de todos los componentes en los tres modos.
- `vendor/gpui`: gpui 0.2.2 con el parche de rendimiento y de medición de texto (`vendor/gpui/GPUI_PATCH.md`).
- CI en `windows-latest`: `cargo fmt --check`, `clippy -D warnings` y `cargo test`.

### Cambiado respecto a la UI original de Selachi
- `Pill::agent(AgentMark)` y `ListRow::agent(AgentMark)` pasan a `brand(asset_path)`: cualquier SVG de 16 px que
  sirva el `AssetSource` de la app.
- `TabIcon::Agent(name)` pasa a `TabIcon::Brand(name)`; `TabModel::agent` / `TabInfo::agent` a `tag`.
- `PanelId` vive en `mk_panels` (sin serde).
- `format_elapsed` devuelve `now` en lugar de `ahora`; `format_elapsed_with(secs, label)` permite elegir el texto.
- Contextos de teclas `Selachi*` → `Mk*`, espacios de acciones `ui_kit_*` → `mk_*`, variables de depuración
  `SELACHI_DEBUG_DROP` / `SELACHI_LAYOUT_DEBUG` → `MK_DEBUG_DROP` / `MK_LAYOUT_DEBUG`.

### Fuera de la biblioteca (siguen en Selachi)
- Marcas de agentes (`AgentMark`), logo, `Wireframe` y el panel de personalización del layout.
