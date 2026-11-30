# Changelog

Formato basado en [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/). El proyecto sigue
[SemVer](https://semver.org/lang/es/); mientras la versión sea 0.x, la API puede cambiar entre menores.

## [Sin publicar]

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
