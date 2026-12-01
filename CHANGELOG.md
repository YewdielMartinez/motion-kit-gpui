# Changelog

Formato basado en [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/). El proyecto sigue
[SemVer](https://semver.org/lang/es/); mientras la versión sea 0.x, la API puede cambiar entre menores.

## [Sin publicar]

### Añadido
- **Lote 3 (superficies y overlays)**:
  - `Menu` (`menu.rs`): panel anclado con `Positioned` (volteo y recorte al viewport), `MenuItem::{action, separator, label}`, `MenuDensity::{Default, Compact}`, entrada `POP` + escalonado `Stagger::MENU` (40 ms), teclado completo (`Down`/`Up`/`Home`/`End`/`Enter`/`Space`/`Esc` con devolución de foco) y `state_layer`.
  - `Select` (`select.rs`) sobre la estética de `Menu`: disparador en `surface_3` con radio `SM` (12 px) y chevron giratorio, menú con radio `MD` (16 px), filas de 32 px (`Radius::SM` 12 px), selección en `selected_fill()` / `on_selected()`, entrada `POP` + `Stagger::MENU` (virtualizada > 50 opciones) y volteo automático.
  - `ContextMenu` (`context_menu.rs`): menú contextual con clic derecho, `Shift+F10` o tecla `Menu`, posicionado dentro del viewport sobre `Menu`.
  - `Popover` (`popover.rs`): posicionamiento con `positioner::resolve_position` (volteo y recorte), `Morph` desde los límites del disparador (320/240 ms), radio `MD` (16 px), `elevation::shadow` y devolución de foco al cerrar con `Esc`.
  - `Tooltip` (`tooltip.rs`): burbuja en cristal inverso (`glass_inverse` 86 % + bisel + `elevation::shadow`), radio 8 px, flecha vectorial de 12×6 px (`bubble_on_side`), fundido de 150 ms y nuevo `TooltipWrap` + `TooltipTimer` (retardo de 400 ms, periodo de gracia global de 300 ms, foco de teclado y `Esc`).
  - `Dialog` (`dialog.rs`): modal `DialogSize::{Sm, Md, Lg, Xl}` y `DialogVariant::{Morph, Sheet}` con velo `scrim`, captura/trampa de foco, `Esc`, cierre por backdrop y devolución de foco al disparador.
  - `Drawer` (`drawer.rs`): hoja lateral/inferior (`DrawerSide::{Left, Right, Bottom}`, `DrawerSize::{Sm, Md, Lg}`) con `ease::SHEET`, `inset` de 8 px en escritorio (0 en ventanas < 680 px) y devolución de foco.
  - `Toaster` + `Toast` (`toast.rs`): pila de notificaciones sobre `ToastManager`, tonos (`Default`, `Success`, `Warning`, `Error`, `Info`), 4 posiciones (`ToastPlacement`), temporizador async por `next_deadline` (pausa en hover, 0 frames en reposo), entrada `POP`, salida `Exit::Left`, arrastre horizontal para descartar y vista estática `Toast::card`.
  - Páginas nuevas en `mk-gallery` (`Menu`, `ContextMenu`, `Dialog`, `Drawer`, `Toast · Toaster`) con sus snippets y actualización de `Popover`, `Tooltip` y `Select`.
- **Lote 2 (controles base, selección, foco e infraestructura de gpui-kit)**:
  - `Button`: variantes `Secondary` (`accent_soft`), `Outlined` y `Text`, tamaños `ButtonSize::{Sm, Md, Lg}` (28 / 32 / 40 px; `Sm` con radio 12, `Md`/`Lg` en cápsula), `Button::roll()` (texto que rueda e inversión de color en 800 ms con `QUINT`), capa de estado `state_layer` (8 % hover, 10 % press) y `press_squash` en `Button`, `IconButton` y `ActionButton`.
  - `Toggle` (en `toggle.rs`): 40×24 px en cápsula, pista `surface_4` con borde `outline` en reposo y `accent` activo, pulgar animado con `Tween` (12 → 16 → 20 px al pulsar) y `.disabled()`.
  - `Checkbox`, `RadioGroup` y `RadioCards` (`RadioCard`): casilla de 18×18 px con check trazado (`DrawPath::check`) + `.indeterminate()`, radios de 18×18 px con punto animado, y tarjetas de radio con `SlideIndicator` (`SWATCH` 450 ms) y `selected_fill()`.
  - `SegmentedControl` (en `segmented.rs`), `Tabs` (`TabItem`, `TabsVariant::{Pill, Underline}`) y `Pill`: cápsula con `SlideIndicator` (`SWATCH` 450 ms) y navegación por flechas (`Left`/`Right`).
  - `TextField`/`TextArea`, `Field` y `UndoHistory` (`undo_history.rs`): deshacer/rehacer (`Ctrl+Z` / `Ctrl+Y` / `Ctrl+Shift+Z`) con coalescencia por intención (`EditIntent`) y transacciones IME atómicas, `FieldSize::{Md, Lg}`, fondo `surface_3`, estado inválido con `error_soft` y sacudida (`shake_with` ±5 px / 300 ms), y envoltorio `Field` (etiqueta, ayuda, error).
  - `Slider` y `RangeSlider` (en `slider.rs`): pista en cápsula de 6 px, pulgar de 18 px con sombra y núcleo de foco, doble clic para `default_value`, y burbuja en cristal inverso con `RollingText`.
  - `Chip` (`ChipKind::{Assist, Filter, Input}`), `Positioned` (`positioner.rs`, volteo y recorte al viewport adaptado de `longbridge/gpui-kit`) y `ToastManager` (`toast_manager.rs`, máquina de estados de notificaciones con pausa por hover).
  - División de `controls.rs` en `segmented.rs`, `toggle.rs`, `slider.rs` y `swatch.rs`.
  - Páginas nuevas `Chip` y `Tabs` en `mk-gallery`, y actualización de las páginas y snippets de todos los controles del lote 2.

### Cambiado
- Selección activa unificada a `Theme::selected_fill()` (`accent_soft`) y `Theme::on_selected()` (`on_accent_soft`) en `Button::secondary`, `IconButton`, `Pill`, `SegmentedControl`, `Tabs`, `RadioCards`, `Chip`, `ListRow`, `FocusCard` y `RadioRow`.
- Anillo de foco unificado con `Theme::focus_ring()` (`accent_strong` `#005EEB` en claro, `accent` `#00AAFF` en oscuro y OLED).
- Opacidad de deshabilitado unificada a `DISABLED_OPACITY` (`0.38`) en botones, `Toggle`, `Checkbox`, `RadioGroup`, `SegmentedControl`, `Pill`, `Select`, `TextField`, `Slider` y `Chip`.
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
