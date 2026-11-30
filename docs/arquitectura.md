# Arquitectura de motion-kit-gpui

Cómo está hecha la librería por dentro y por qué. Para crear componentes, ver
[guia-de-componentes.md](guia-de-componentes.md).

## Capas

```
app (Selachi u otra)
  └─ mk_panels  contrato de paneles y pestañas (sin UI propia)
  └─ mk_ui      componentes + motion + testing + auditoría de layout
       └─ mk_icons  iconos y su fuente de assets
       └─ mk_theme  tokens, temas, fuentes, curvas y resortes
            └─ gpui 0.2.2 parcheado (vendor/gpui)
```

Dependencias solo hacia abajo. `mk_theme` no conoce componentes; `mk_ui` no conoce apps;
ninguna crate tiene textos de interfaz fijos ni idioma.

## mk_theme

- `Theme` es `Copy`: `Theme::light()`, `dark()`, `oled()`, `for_mode(Mode)`,
  `from_palette(PaletteId, Mode)` (las 19 paletas del web) y `with_accent(..)` (deriva `accent_strong`,
  `accent_soft` y los textos sobre acento).
- `Colors`: superficies `surface_0..4`, `text`, `muted`, `outline`, acentos, estados
  (`success`, `warning`, `error`, `info`) y colores de terminal. `mk_roles()` da los 23 roles `--mk-*`.
- Atajos con las decisiones del usuario: `focus_ring()`, `selected_fill()`, `on_selected()`.
- `tokens.rs` es **generado** por `scripts/gen-themes.mjs` desde `tokens.css` + `themes/*.css` del
  motion-kit web: no se edita a mano. Hay tests de contraste por paleta y un test que fija las
  diferencias entre los temas por defecto y las paletas web.
- `motion`: `Ease` (bezier, `linear()` del web y curvas GSAP), `Spring` (resortes del web con solución
  analítica), `duration` (escala de escritorio 120/200/320 para tooltips y fundidos cortos).
- `fonts`: DM Sans y Geist Mono embebidas (`fonts::embedded()`), registradas por la app al arrancar.

## mk_icons

- `Icon` y `FileIcon` (enums) → ruta de SVG; `icon(Icon, size, color)` pinta con tinte.
- `Assets` / `ASSETS`: `AssetSource` de gpui con los SVG embebidos. Una app puede encadenar su propia
  fuente (Selachi sirve primero los de la librería y luego sus logos y marcas de agentes).
- Test `svg_rules`: 16×16, `fill="#fff"`, `crispEdges`, solo `<rect>` enteros.
- Pendiente (decisión del usuario): segundo set de **trazo** web y selector de set.

## mk_ui

- Componentes `RenderOnce` sin estado (la app guarda el valor) o entidades con estado
  (`TextField`, `Select`, `SelectionGroup`).
- `focus`: anillo solo con teclado (`InputModality`), `wire` para engancharlo a un elemento.
- `measure`: `MeasuredWidth` y `WidthClass`/`WindowClass` para diseños adaptables (XS..XL).
- `selectable`: texto seleccionable (`SelectableText`, `SelectionGroup`) con copia.
- `layout_probe` / `layout_audit`: sondas que registran cajas y textos pintados para tests que
  detectan texto en columna, solapes y desbordes.
- `testing` (feature `test-support`): ventana de test y entrada simulada dentro de gpui.

### Capa de movimiento (`mk_ui::motion`)

- **Reloj**: `now()` (congelable en tests con `motion::testing::freeze_clock`).
- **Frames**: `request_frame(window)` cuenta y pide un frame; `Tween::tick` / `SpringValue::tick`
  lo hacen solos mientras se mueven. Nada pide frames en reposo.
- **Valores**: `Tween<T: Lerp>` (duración + curva, redirigible sin saltos) y `SpringValue`
  (integración a 1 kHz, se detiene y deja la velocidad a 0 al llegar).
- **Efectos por evento**: guardan `Option<Instant>`; `progress(start, dur, now)` + `ease.solve`.
- **Movimiento reducido**: `MotionPreference::{System, Reduce, Full}`; `System` lee
  `SPI_GETCLIENTAREAANIMATION` de Windows. Reducido = estado final, sin frames.
- **Módulos**: `tween`, `spring_value`, `lerp`, `stagger`, `state` (capas y elevación), `press`,
  `shake`, `ring`, `enter_exit`, `collapse`, `rolling_text`, `indicator`, `morph`, `burst`,
  `draw_path`, `confetti`, `internal` (privado). La API pública está fijada por
  `crates/mk_ui/tests/motion_api.rs`.
- **Límites de GPUI**: sin transformaciones, filtros ni blur; la escala se hace con una caja interior,
  el blur con opacidad.

## mk_panels

Solo el contrato: `PanelProvider` (crea la vista de un panel), `PanelRegistry`, `PanelZone`
(sidebar, derecha, principal…), `PanelCtx`, `TabModel`/`TabHandle`/`TabInfo`/`TabIcon`,
`CloseCheck`, `format_elapsed[_with]`. El acoplado, los presets y la persistencia los pone cada app
(en Selachi viven en `ui_layout`). Pendiente: paneles redimensionables (lógica de gpui-kit).

## Galería (examples/gallery, binario `mk-gallery`)

- `pages/registry.rs`: tabla `REGISTRY` de `PageDef` (id, sección, título ES/EN, `render`, alias,
  snippets, `on_open`). Añadir una página = un archivo + una línea.
- `pages/<sección>/…`: una página por archivo; `pages/motion/` un archivo por grupo de primitivas.
- `snippets/<página>.rs`: código que **compila** con bloques `// [clave]` … `// [/]`; los tests
  comprueban que cada clave existe, no se repite y se usa.
- `i18n.rs` (ES/EN), `code.rs` (bloque de código con copia), `nav.rs` (navegación por índice del registro).
- Flags: `--page`, `--theme`, `--lang`, `--accent`, `--size`, `--open` para capturas reproducibles.
- `release.yml`: con un tag `v*` compila `mk-gallery.exe` y lo adjunta a un release **borrador**.

## gpui parcheado (vendor/gpui)

gpui 0.2.2 con tres cambios propios (detalle en `vendor/gpui/GPUI_PATCH.md`, parche en
`patches/gpui-motion-kit.patch`):

1. vsync bajo demanda (no despierta la CPU en reposo),
2. texturas de paths perezosas,
3. medida de texto correcta (caché por ancho exacto, reajuste en prepaint, min-content = palabra más ancha).
   Sin el 3 los textos salen en columna o se desbordan.

Las apps lo usan con `[patch.crates-io] gpui = { git = "https://github.com/YewdielMartinez/motion-kit-gpui" }`.
Actualizar gpui exige rehacer y volver a verificar el parche.

## CI y releases

- `ci.yml` (windows-latest): fmt, clippy `-D warnings`, tests. Solo Windows: el parche y la detección
  de movimiento reducido son de Windows y no se ha verificado Linux/macOS.
- `release.yml`: galería en borrador de release.
- No hay versiones publicadas en crates.io (depende de un gpui parcheado): se consume por git y
  conviene fijar `rev`.
