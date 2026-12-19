# Plan de port por lotes: motion-kit web → motion-kit-gpui

Entradas: `docs/teoria-de-diseno.md` (reglas y tokens), `docs/inventario-componentes.md` (qué se porta y
con qué API). El lote 0 está hecho: los tokens web se generan en `mk_theme::tokens`
(`scripts/gen-themes.mjs`), y están `Theme::from_palette`, `MkRoles`, `TypeStyle`, `motion::{Ease,
LinearEase, Spring, ease, spring, duration::web}` y estos documentos. El lote 1 (capa de movimiento) también está hecho (ver su sección).

## Reglas para trabajar en paralelo sin conflictos

1. **Un componente, un archivo:** `crates/mk_ui/src/<componente>.rs` (o una carpeta si es grande) y
   `examples/gallery/src/pages/<componente>.rs`. Un agente solo toca sus archivos.
2. **Archivos compartidos con dueño único por lote**: `crates/mk_ui/src/lib.rs` (los `mod` y `pub use`),
   la navegación de la galería (`nav.rs`, `pages/mod.rs`), `snippets.rs`, `i18n.rs`, `mk_icons/src/icon.rs`
   y `README.md`/`CHANGELOG.md`. Los agentes dejan en su informe las líneas que hay que añadir. Un
   **integrador** las aplica al cerrar el lote (sin commit: los commits los hace el usuario).
3. **Páginas de la galería (hecho en el lote 1):** una página es un archivo y una entrada en el registro
   `examples/gallery/src/pages/registry.rs` (`REGISTRY: &[PageDef]`). `PageDef::new(id, section, title,
   render)` con `title: (es, en)` (`same("Nombre")` si es igual en los dos idiomas) y `render: fn(&mut
   Gallery, &P, &mut Window, &mut Context<Gallery>) -> AnyElement` (acaba en `p.section_page(lead,
   blocks)`); builders `.snippets(&["clave"])`, `.aliases(&["alias"])` y `.on_open(fn)` (para `--open`).
   Pasos: (1) `pages/components/<nombre>.rs` con la función `render`; (2) `pub mod <nombre>;` en
   `pages/components/mod.rs`; (3) una línea en `REGISTRY` dentro del grupo "Componentes"; (4) si
   muestra código, `snippets/<nombre>.rs` (fragmentos que compilan, entre `// [clave]` y `// [/]`) y su
   nombre en `snippets/mod.rs`. El estado propio de una página va en `Gallery::state::<T>()`. El
   integrador aplica los pasos 2–4 al cerrar el lote.
4. **Dependencias:** nadie usa una primitiva de movimiento que no esté en `main`. El lote 1 va primero y
   los demás dependen de él. Dentro de un lote, los componentes no dependen entre sí salvo donde se
   indica (→).
5. **Sin romper la API:** se añaden variantes y builders. Si un arreglo cambia el aspecto de un componente
   existente (radios, alturas), se apunta en `CHANGELOG.md` y se comprueba Selachi
   (`cargo test` de su workspace + capturas) antes de fusionar.

## Criterios de aceptación (por componente)

- **API**: builder sin estado propio (quien lo usa guarda el valor) o entidad documentada si necesita
  estado (texto, animación interrumpible). Recibe `&Theme`; los textos visibles se pasan por parámetro.
  Tiene docstring con un ejemplo.
- **Estados**: inicial, hover, press, foco de teclado, selección, deshabilitado y, cuando aplique, vacío,
  error y carga, con los valores de la teoría (§7) y de sus tokens (`tokens::*`, `theme.mk_roles()`).
- **Movimiento**: la microinteracción firma del inventario, con las curvas y duraciones web; se puede
  interrumpir; **0 frames pedidos en reposo**; con movimiento reducido llega al estado final sin
  desplazamiento y los callbacks se siguen disparando.
- **Teclado**: parada de `Tab`, anillo solo con teclado, flechas, `Enter`/`Espacio`, `Esc` (vuelve el foco
  al disparador).
- **Galería**: una página por componente con todas las variantes y estados en vivo, una columna "Foco de
  teclado" forzada y un fragmento de código que compila (`snippets.rs`). Funciona en claro, oscuro y
  OLED y con al menos dos paletas web (`Theme::from_palette`).
- **Paridad con el playground**: captura con `scripts/shot.ps1` de la página a 640×460 (la tarjeta del
  playground) y a tamaño grande. La nota de paridad (en la página de la galería o en el informe) recoge
  tamaños, radios, colores de rol, curva y duración frente a la demo web, y cada diferencia con su motivo
  (densidad de escritorio, sin blur, etc.).
- **Tests**: lógica de estado; `layout_audit` (sin columnas de letras ni texto fuera de su región);
  movimiento reducido (estado final al instante); coste en reposo (después de asentarse no se pide
  `request_animation_frame`; lo da el ayudante de test del lote 1); y teclado.
- **Verificación**: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` y
  `cargo test --workspace` limpios.

---

## Lote 1: capa de movimiento (bloquea a todos los demás)

Diseño en la teoría §8.6. Cinco agentes en paralelo después de 1a:

| Tarea | Archivos | Contenido | T |
|---|---|---|---|
| **1a Núcleo** (primero, solo) | `mk_ui/src/motion/{mod,tween,spring_value,lerp,stagger,state}.rs` | `Tween<T>`, `Lerp` (f32, Point, Size, Bounds, Rgba, Hsla), `SpringValue`, `stagger()`, `state_layer()`, `DISABLED_OPACITY`, `elevation::{shadow, shadow_soft}`, lectura del movimiento reducido del sistema (`SPI_GETCLIENTAREAANIMATION`) y el ayudante de test "no pide frames en reposo" | M |
| 1b Primitivas de elemento | `motion/{press,shake,ring,enter_exit,collapse}.rs` | `press_squash`, `shake`, `ring_pulse`, `enter(Rise/Pop/Soft)` + escalonado, `exit(Up/Left/Down)`, `collapse` | M |
| 1c Cifras y texto | `motion/rolling_text.rs` | `RollingText` (rollDigits, slot-text), `TweenNumber` (countTo) | M |
| 1d Indicador y origen físico | `motion/{indicator,morph}.rs` | `SlideIndicator` (medición en prepaint, `SWATCH` 450 ms o `spring::DOCK_PILL`), `morph_rect` | M |
| 1e Canvas | `motion/{burst,draw_path,confetti}.rs` | `Burst`, `DrawPath` (progreso sobre un path, para check, líneas y ramas), `Confetti` | M |
| G Galería | `examples/gallery/...` (agente de la galería) | Registro de páginas por archivo (regla 3) + página "Movimiento" con cada primitiva, las 29 curvas (`ease::ALL`) y los resortes, y un contador de frames | M |

**Estado: hecho** (integrado en el commit «Integración del lote 1»). Commits de las tareas: 1a `baba07a`,
1b `4efa038`, 1c `6be4339`, 1d `287b9c0`, 1e `0cdd535`, G (registro de páginas) `3a91a20`; la página
Movimiento con una demo en vivo por primitiva y fragmentos que compilan, la API pública y los
`pub use` de la raíz, en el commit de integración.

**API pública de `mk_ui::motion`** (lista cerrada: los `pub use` de `motion/mod.rs` son uno a uno, sin
globs, y los ayudantes compartidos —easings GSAP, `run_progress`, `drive_frames`, `scaled_box`,
`keyframes`— viven en el módulo privado `motion/internal.rs`; el test `crates/mk_ui/tests/motion_api.rs`
usa cada elemento y los `compile_fail` de la doc de `motion` comprueban que no se filtran). En la raíz
de `mk_ui` están además `Tween`, `SpringValue`, `Stagger`, `SlideIndicator`, `IndicatorMotion`, `Morph`,
`RollingText`, `TweenNumber`, `NumberFormat`, `Burst`, `DrawPath`, `Confetti`, `Enter`, `Exit` y las
funciones `enter`, `exit`, `press_squash`, `shake`, `ring_pulse`, `collapse`.

**Diferencias de API respecto al plan** (informadas por 1b y la integración):

- `press_squash(el, size, pressed_at)` y `collapse(el, height, started)` reciben el **tamaño** del
  elemento: gpui no tiene transformaciones, así que la escala es un cambio de tamaño dentro de una caja
  fija. Lo mismo `enter_sized` para `Pop` y `Soft` (`enter` solo mueve y funde).
- `enter` / `exit` / `shake` / `ring_pulse` / `collapse` / `press_squash` toman un `Option<Instant>` que
  guarda quien los usa (`None` = sin efecto: visible y en su sitio); no hay estado oculto. Cada fila del
  escalonado deduce su progreso de un único instante del contenedor.
- **Sin desenfoque** (`blur`): gpui no tiene filtros; `enter` / `exit` y `RollingText` compensan con
  opacidad (y desplazamiento), como indica la teoría §8.3. `slot-text` tampoco inclina las letras.
- Extremos redondos de `DrawPath`: son dos puntos en los extremos, no un `LineCap` real.

**Pendientes derivados del lote 1:**

- **Tamaño medido** (estado de elemento de gpui): que `press_squash`, `collapse` y `enter_sized` midan
  el elemento en prepaint y no pidan `size` / `height` explícitos.
- **Extremos redondos de verdad** en `DrawPath` (y trazos con esquinas redondeadas): necesitan `lyon` /
  `LineCap` (la opción de `StrokeOptions` no es alcanzable desde `mk_ui`).
- **Reiniciar `press_squash` a mitad de gesto salta** (vuelve a bajar desde 1,0 en vez de desde la
  escala actual; como mucho 5 % / 10 % durante 100 ms).
- El contador de frames de la galería cuenta también los 2–4 renders del arranque (foco, ventana)
  antes de quedarse quieto; para una prueba estricta de «0 frames» usar `motion::testing::assert_idle`.

Aceptación propia: tests de retarget sin salto, de que el resorte converge y se detiene, de `stagger`, de
que `RollingText` solo rueda los dígitos que cambian, de movimiento reducido y de 0 frames en reposo.

## Lote 2: arreglos de los controles base (lista de desviaciones 1–8 y 12)

| Componente | Archivo | Origen web | T |
|---|---|---|---|
| `Button` + variantes (Tonal/Primary/Outlined/Text) + tamaños + `roll()` | `button.rs` | `.mk-button` | M |
| `Toggle` (40×24, el pulgar crece, `Tween`) | `toggle.rs` (sale de `controls.rs`) | `.mk-switch` | S |
| `Checkbox` (18, el check entra) + `RadioGroup` (`RadioCards` con indicador) | `checkbox.rs` | `.mk-checkbox`, `radio-group` | M |
| `SegmentedControl` + `Tabs` (cápsula + `SlideIndicator`) | `segmented.rs`, `tabs.rs` | `.mk-segmented`, receta `tabs` | M |
| `TextField` + `Field` (anillo interior, inválido + `shake`, etiqueta y ayuda) | `text_field/`, `field.rs` | `.mk-field` | M |
| `Slider` + `RangeSlider` (burbuja + `RollingText`) | `slider.rs` (sale de `controls.rs`) | `range-slider` | M |
| `Chip` (filter, input) | `chip.rs` | `.mk-chip` | S |

Conflicto previsto: `controls.rs` contiene `Toggle`, `Slider`, `SegmentedControl` y `SwatchRow`. **La
tarea de `Toggle` divide primero `controls.rs` en archivos** (un cambio mecánico, sin cambiar comportamiento, que el usuario commitea antes) y las
demás parten de ahí.

## Lote 3: superficies y overlays

| Componente | Archivo | T | Depende |
|---|---|---|---|
| `Menu` | `menu.rs` | M | — |
| `Select` sobre `Menu` | `select.rs` | M | → Menu |
| `ContextMenu` | `context_menu.rs` | M | → Menu |
| `Popover` (morph desde el disparador) | `popover.rs` | M | — |
| `Tooltip` (flecha, sombra, fundido) | `tooltip.rs` | S | — |
| `Dialog` (morph o sheet, velo, foco) | `dialog.rs` | L | — |
| `Drawer` | `drawer.rs` | M | — |
| `Toaster` + `Toast` | `toast.rs` | M | — |

`Menu` se entrega primero; `Select` y `ContextMenu` empiezan cuando está en `main`.

## Lote 4: iconos y iconos animados

| Tarea | Archivos | T |
|---|---|---|
| ~35 iconos pixel art nuevos (mapeo del inventario §5.3). **Antes, confirmar el estilo con el usuario.** | `mk_icons/assets/icons/*.svg`, `icon.rs` (dueño único) | M |
| `AnimatedCheck`, `CopyButton` | `animated_icons/check.rs`, `copy_button.rs` | S |
| `NotificationBell` | `notification_bell.rs` | S |
| `StatusDot` + `StatusPill` | `status.rs` | S |
| `Disclosure` / `Accordion` (chevron que gira + altura) | `disclosure.rs` | S |
| `SidebarToggle` (burger) | `sidebar_toggle.rs` | S |

## Lote 5: feedback y estado

`Progress` (barra, anillo, indeterminado), `Skeleton`, `SaveStatus`, `AsyncState`, `FadeIn`,
`EmptyState` (entrada escalonada), `LoadingButton` y `NumberStepper` (quantity). Ocho archivos
independientes; S/M.

## Lote 6: navegación y disposición

`Toolbar` (slime), `Breadcrumb`, `ScrollArea`, `Resizable` → `SplitView`, `VirtualList` (entrada de
filas nuevas), `Pagination`, `StepIndicator` + `Steps`. `CommandPalette` (L) va en una tarea propia
porque depende de `Menu` (lote 3) y de `ScrollArea`.

## Lote 7: datos

`TreeView` (L) → `FileExplorer`, `JsonViewer`; además `CodeBlock`, `Timeline` (`DrawPath`),
`ActivityFeed`, `Heatmap`, `StatCard` + `Sparkline`. `TreeView` va primero; los demás en paralelo.

## Lote 8: color y gráficas

`ThemePicker` (sobre `Palette::all()`), `ColorSlider`, `ColorArea`, `ColorField` → `ColorPicker`;
`Chart` (línea, área y barras) + `ChartTooltip`; `RadialMeter`.

## Lote 9: formularios avanzados

`MultiSelect`, `TagInput`, `PasswordField`, `TimeField`, `Calendar` (+ rango), `HoverCard`,
`RadioCards` (si no cupo en el lote 2) y `OtpInput`.

## Lote 10: botones expresivos y piezas P2/P3

`HoldButton`, `LikeButton`, `BadgeButton`, `PillButton`, `NotificationStack`, `DrilldownMenu`,
`BranchNav`, `PageDots` y `AgentDots` (voice-dots para el estado de agentes).

## Lotes 11+: catálogo P3 y adaptaciones (B)

`DataTable` (L) → `EditableTable`, `DateRangePicker`, `DateTimePicker`, `WheelPicker`, `FuseButton`,
`SlideConfirm`, variantes de slider (`origin`, `elastic`, `BarSlider`), `PieChart`, `RadarChart`,
`SankeyChart`, `FilterBuilder`, `SortableList` + `Reflow`, `DragRuler`, `LocalClock`, y los B del
inventario (cristal, `Dock`, `BentoGrid`, `CommandIsland`, `GlassToggle`, `SignaturePad`, `Waveform`,
`AiMascot`...). Aparte: **generación HCT de temas** (`generateTheme(seed, variant)`) en `mk_theme` con
la crate `material-colors`, para que `with_accent` dé los 37 roles como en el web.

---

## Decisiones pendientes del usuario (bloquean partes concretas)

1. **Selección activa:** gris (`surface_3`, línea Selachi) o `accent_soft` (web). Propuesta: gris en
   navegación, pestañas y filas; `accent_soft` en segmentados de ajustes, chips de filtro y
   radio-tarjetas. Afecta a los lotes 2 y 6.
2. **Anillo de foco en modo claro:** `#00AAFF` da 2,6:1 sobre `#FBF9FC`. Propuesta: `accent_strong`
   (`#005EEB`), como la landing. Afecta al lote 2.
3. **Textos del OLED** (`E4E2E5`/`C5C6CE` frente a `FFFFFF`/`A1A1A1` del web): dejarlos como en Selachi o
   igualarlos al web.
4. **Estilo de los ~35 iconos nuevos** antes del lote 4.
5. **Duraciones:** adoptar 450 ms para las transiciones de estado de los controles (teoría §8.2).

## Decisiones del usuario (2026-11-30) — sustituyen a las propuestas de arriba

1. **Selección activa:** `accent_soft`, como en el motion-kit web, en todos los componentes (navegación, pestañas, filas, segmentados, chips).
2. **Anillo de foco:** `accent_strong` (`#005EEB`) en modo claro; `#00AAFF` en oscuro y OLED.
3. **Duraciones:** la escala web (250 / 450 / 700 ms) para las transiciones de estado de los controles.
4. **OLED:** colores del web (texto `#FFFFFF`, muted `#A1A1A1`, outline `#6E6E6E`, surface_1 `#0C0C0C`).
5. **Iconos:** se mantienen **los dos estilos**: los iconos de trazo del web (SVG de `icons.ts` y Material Symbols) y el set pixel-art 16×16. `mk_icons` ofrece ambos (p. ej. `IconSet::Stroke` / `IconSet::Pixel`, elegible por tema o por llamada) y los ~35 nuevos se hacen en los dos estilos.

## Regla de commits (usuario, 2026-11-30)

Ningún agente hace commits ni push en este repo. El usuario hace todos los commits para que no aparezca
ningún asistente como coautor. Cada agente deja sus cambios sin commitear, lista los archivos y propone
un mensaje de commit en su informe. El trabajo en paralelo sigue siendo seguro porque cada agente tiene
archivos propios (reglas de arriba); el integrador de cada lote revisa el conjunto antes de que el
usuario lo commitee.

## Pendiente: traer al kit lo nuevo de Selachi y Dronte (decisión del usuario, 2026-12-19)

motion-kit-gpui es la base común del workspace del usuario: todos sus proyectos deben compartir la misma
línea de diseño. Los iconos y componentes nuevos que nazcan en Selachi o en Dronte se mueven aquí y las
apps pasan a usarlos desde el kit, sin copias locales.

1. Inventario de lo que no es propio de cada app:
   - Iconos (en sus dos estilos, píxel y línea): `dronte/assets/icons` y `icons-stroke` (shield,
     diagram, maximize-editor, maximize-results, new-query, export, format-*, type-*, engine-*…) y
     los iconos propios de Selachi en `ui_kit`.
   - Componentes: barras compactas (`dronte_app::widgets::compact`), popover anclado al botón con
     cierre por interruptor, rejilla de tarjetas para elegir una opción, altos de fila derivados
     de la tipografía (`widgets::rows`), cabecera plegable de lista con «Quitar terminadas»
     (delegaciones de Selachi) y lo equivalente en `ui_kit` de Selachi.
2. Portar cada pieza a `mk_icons` / `mk_ui` con su test y su entrada en la galería y en
   `docs/inventario-componentes.md`.
3. Cambiar Selachi y Dronte para que usen la versión del kit y borrar las copias locales.

Sin commit ni push: los hace el usuario.
