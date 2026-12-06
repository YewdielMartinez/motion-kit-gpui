# Changelog

Formato basado en [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/). El proyecto sigue
[SemVer](https://semver.org/lang/es/); mientras la versión sea 0.x, la API puede cambiar entre menores.

## [Sin publicar]

### Añadido
- **MK-1: huecos que dejaban a Selachi con widgets caseros**:
  - `Badge` (`badge.rs`, etiqueta estática con tonos y tamaños) y `SectionHeader` (`section_header.rs`, cabecera plegable compacta con cuenta y acciones al pasar el ratón).
  - `Scrollbar` (barra de `ScrollArea` suelta para cualquier `ScrollHandle`) y barra en `VirtualList` (`.scrollbar(bool)`, activa por defecto).
  - `ScrollArea` con teclado: `.keyboard(true)`, `.tab_stop(true)`, `.track_focus(&handle)`, `scroll_by_key` y `key_scroll_target` (flechas, AvPág/RePág, Inicio/Fin, Espacio); anillo interior tras teclado.
  - `ReflowList` (`motion/reflow_list.rs`): `reflow` de alto nivel para listas y tiras de pestañas con entrada, movimiento y salida animada (fantasma de 250 ms), `reflow_exit_opacity`.
  - `ContextMenuHandle` + `ContextMenu::handle`: abre el mismo menú desde un botón «⋯» (`open_at`, `open_below`, `toggle_below`, `close`, `is_open`).
  - `CommandPalette`: `.anchor_to(bounds)`, `.placement(..)`, `.width(..)`, `.scrim(..)` (popover anclado que se voltea y se recorta) y `.filtered_externally(true)` + `CommandItem::match_positions` (filas ya filtradas).
  - `Button::passthrough` y `GhostButton::passthrough`; `testing::wheel_at` (rueda en tests).
  - Galería: páginas `badge` (Badge + SectionHeader) y `reflow-list`; ejemplos nuevos en `scroll-area` (columna flex, `VirtualList` con barra), `context-menu` (filas con «⋯») y `command-palette` (anclada + filtrado externo).
- **Paridad web completa en `Reflow`, overlays y controles clave**:
  - **Primitiva `Reflow` FLIP (`motion/reflow.rs`) + demo en `Movimiento` (`examples/gallery/src/pages/motion/reflow.rs`)**: `ReflowState`, `reflow_container` (coordenadas relativas al origen para inmunidad al scroll) y `reflow_item` (vuelo interrumpible con `.shrink()`/`.flex_none()`).
  - **Anclaje global al viewport de ventana**: `Drawer`, `Dialog` y `CommandPalette` envueltos en `deferred(anchored())` en `(0, 0)` con `Corner::TopLeft`, evitando desfases al abrir desde contenedores anidados o desplazados y corrigiendo los bordes y curvas de entrada/salida del `Drawer`.
  - **`Morph` web (`700/500 ms` `Dialog`, `450/320 ms` `Menu`/`Select`)**: entrega de color desde el disparador (`face_opacity` 300 ms, `.origin_color`/`.origin_radius`), salida `power3.in` al replegarse y transformación física compartida en `Menu` y `Select` sin ocluir el disparador.
  - **`Breadcrumb` editorial**: enlaces limpios con subrayado `WIPE` izquierdo→derecho, página actual en `SEMIBOLD`, botón «…» compacto y `Reflow` FLIP al expandir o cambiar de ruta.
  - **`FileExplorer`**: transición direccional con instantánea saliente inerte, `Reflow` FLIP en ordenación/CRUD y vuelo de iconos `Lista ↔ Grid`, reducción `220 ms` (`delete_shrink_at`) previa a eliminar y fantasma de arrastre con inclinación por velocidad y pulso en destino.
  - **`Toolbar` web (`toolbar.rs`)**: rail cápsula invertido (`mix(text 86%, bg)` / gota en `bg` / icono en `text`), botones icónicos circulares con zoom `1.1x` en hover (`350 ms SWATCH`), slime elástico de 3 fases (`680 ms`, compresión transversal a `0.84` y rebote elástico), squish al re-pulsar la herramienta activa (`550 ms`) y píldora tooltip deslizante (`280 ms Pop` / `320 ms SWATCH` / `180 ms`).
- **Auditoría y paridad de animaciones y microinteracciones (Lotes 2–8)**:
  - **Lote 2 (controles base)**: `Checkbox` (pop en guion indeterminado), `RadioGroup`/`RadioCards` (pop `0→8 px` y `press_squash`), `SegmentedControl`/`Tabs`/`Pill` (`press_squash` sin deformar `SlideIndicator`), `Slider`/`RangeSlider` (crecimiento del pulgar `CLICK` + burbuja `POP`), `SwatchRow` (`press_squash` + `POP`), `Toggle` (`refresh` inmediato) y `TextField` (transición suave de anillo y fondo).
  - **Lote 3 (overlays y superficies)**: `Dialog`/`Drawer` (velo `SIGNATURE` separado y fundido suave sin `origin`), `Menu`/`ContextMenu`/`Popover`/`Select` (devolución de foco en clic fuera, cascada `Stagger::MENU` en `Popover`, chevron `0°→180°` y transición del valor elegido en `Select`), `Tooltip` (pop `220 ms`, salida `120 ms`, periodo caliente `< 400 ms`, `TextSwap` suave) y `Toaster` (pila `16 px` / `-5 %`, despliegue en hover y descarte por rueda/arrastre vertical).
  - **Lotes 4 y 5 (feedback y estado)**: `NotificationBell` (badge `ELASTIC` + `RollingText`), `SaveStatus` (`ring_pulse` + `RollingText` en tiempo + `shake` y entrada `350 ms` en error), `LoadingButton` (cruz `DrawPath` en error), `NumberStepper` (giro `±15°` en botones), `Disclosure`/`SidebarToggle` (interrupción suave con `Tween`/pose actual), `EmptyState` (`EMPTY_STATE_STAGGER` de `60 ms`) y `Progress` determinado (`Tween` de valor en `700 ms` `SWATCH`).
  - **Lotes 6 y 8 (navegación, disposición, color y gráficas)**: `Breadcrumb` (cascada izquierda `40 ms` y subrayado `WIPE`), `Pagination` (`SlideIndicator`, inclinación en flechas y pop en ventana), `Resizable`/`SplitView` (efecto goma `rubber_band_pane_ratios`, burbuja `%` y retorno en doble clic), `ScrollArea` (barra `6→10 px` y cancelación por teclado), `Toolbar` (pellizco transversal slime), `Steps` (`RollingText` en contador y `Pop`), `CommandPalette` (`SlideIndicator` en lista), `ThemePicker` (hover squircle `RADIUS_HOVER`), `ColorSlider` (lupa `200 ms` sin retraso al arrastrar), `Chart` (transición en vivo y `end_pill` `Pop`), `ChartTooltip` (`RollingText` por serie) y `RadialMeter` (stagger de anillos y énfasis `Tween`).
  - **Lote 7 (`TreeView`, `JsonViewer`, `Timeline`, `ActivityFeed`, `Sparkline`, `StatCard`, `Heatmap`, `VirtualList`, `FileExplorer`)**: píldora deslizante + entrada escalonada `25 ms` + resaltado en `TreeView`; muestras de color inline `12×12`, copia por fila/JSONPath/`Ctrl+C` y flash `450 ms` en `JsonViewer`; riel recorrido en acento, nodos por estado, grupos y pop al añadir en `Timeline`; avatares deterministas con insignia, resaltado `900 ms` y píldora «↑ N novedades» + «Cargar más» en `ActivityFeed`; rebote final `Pop` en `Sparkline`; barra de meta + `RollingText` + empujón en `StatCard`; `ScrollArea` horizontal, etiquetas y burbuja en `Heatmap`; píldora de posición y paginación en `VirtualList`; transición `List ↔ Grid` y destello/pop CRUD en `FileExplorer`.
- **Lote 8 (color y gráficas)**:
  - `ThemePicker` (`theme_picker.rs`): selector de paletas sobre `Palette::all()` (10 visibles por defecto / 19 con `.show_hidden(true)`) con bolas de `32 px` que transicionan su radio `16 → 10 px` en `500 ms` (`ease::SWATCH`), entrada escalonada (`260 ms` + `10 ms`), `press_squash` y navegación completa por teclado.
  - `color_math` (`color_math.rs`): conversiones `Rgba` ↔ `Hsva` / `Hsla`, parseo CSS (`#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`, `rgb()`, `hsl()`) y formateo (`ColorFormat::{Hex, Rgb, Hsl}`).
  - `ColorSlider` (`color_slider.rs`) y `ColorArea` (`color_area.rs`): deslizadores de los 8 canales (`ColorChannel`) y canvas 2D saturación × brillo con pista degradada, damero en opacidad, pulgar `SWATCH` (`350 ms`) en teclado/cambios externos y `0.0` lag al arrastrar, lupa flotante con volteo superior y lectura `RollingText`.
  - `ColorField` (`color_field.rs`) y `ColorPicker` (`color_picker.rs`): campo de color con muestra de `24 px` (transición `250 ms`, borde discontinuo en parcial inválido, pop al confirmar, `motion::shake` al rechazar, `Escape` revierte) y selector completo en `Popover` o `inline` sincronizado con `Hsva` y `SwatchRow`.
  - `Chart` (`chart.rs`) y `ChartTooltip` (`chart_tooltip.rs`): gráficas `Line`, `Area` (con `lower_values`), `Bar`, `StackedBar` y `Composed` con huecos `None`, base en cero, rejilla fina, entrada animada (`600 ms` `SIGNATURE`), guía/marcadores activos, teclado y tarjeta tooltip en `surface_3` con `Enter::Pop` (`250 ms`), deltas `▲/▼ %`, `.share(bool)`, fila `Total` y pin clicable.
  - `RadialMeter` (`radial_meter.rs`): medidor radial de anillo único (`270°`/`360°`) o anillos concéntricos con extremos redondeados, barrido de `700 ms` (`ease::SIGNATURE`), contador central `TweenNumber`, leyenda interactiva y navegación por teclado.
  - Páginas nuevas en `mk-gallery` (`ThemePicker`, `ColorSlider`, `ColorArea`, `ColorField`, `ColorPicker`, `Chart`, `ChartTooltip`, `RadialMeter`) con snippets compilables y foco forzado.
- **Lote 7 (datos) y paridad de `FileExplorer` / galería**:
  - `TreeView` (`tree_view.rs`): árbol virtualizado sobre `VirtualList` con ramas expandibles, rotación de chevron `0→90°`, casillas de tres estados (`CheckState::{Unchecked, Indeterminate, Checked}`, `toggle_check_subtree`), filtro incremental con auto-expansión de ancestros y navegación por teclado.
  - `FileExplorer` (`file_explorer.rs`): rediseñado con layout de dos paneles (árbol de carpetas `TreeView` + panel principal), `Breadcrumb` + barra de herramientas (`Subir`, `Nueva carpeta`, `Renombrar F2`, `Eliminar Supr`, `Lista / Grid`), ordenación natural (`FileSortKey`, `FileSortDir`), transición lateral de `340 ms`, renombrado inline con `shake` en nombre duplicado, multi-selección (`Ctrl`/`Shift`/`Ctrl+A`), corte/pegado (`Ctrl+X`/`Ctrl+V`) y barra de estado.
  - Galería (`mk-gallery`): corregidos los observers reentrantes de búsqueda en `TreeView`/`JsonViewer` y habilitado el scroll del navbar lateral con `Pill::passthrough` y `ScrollArea`.
  - `JsonViewer` (`json_viewer.rs`): analizador JSON sin dependencias externas (`parse_json`, `JsonValue`, `json_to_tree`), renderizado en `Geist Mono` con colores semánticos por tipo, búsqueda y botón de copiar (`CopyButton`).
  - `CodeBlock` (`code_block.rs`): bloque de código en `Geist Mono` con numeración opcional, líneas destacadas, soporte de `HighlightStyle` por rangos UTF-8, desplazamiento en `ScrollArea` y `CopyButton`.
  - `Timeline` (`timeline.rs`) y `ActivityFeed` (`activity_feed.rs`): cronología vertical con conector trazado mediante `DrawPath` en `500 ms` (`ease::SIGNATURE`) + entradas escalonadas, y flujo agrupado por días (`group_activities_by_day`) con animación individual solo para novedades en vivo.
  - `Heatmap` (`heatmap.rs`): calendario de actividad en 5 niveles de intensidad (`heatmap_level`, `heatmap_level_color`) para claro, oscuro y OLED con lectura al señalar o seleccionar y leyenda.
  - `Sparkline` (`sparkline.rs`) y `StatCard` (`stat_card.rs`): minigráfica vectorial en `canvas` con relleno opcional y trazado progresivo (`450 ms`), y tarjeta KPI con conteo `TweenNumber`, tendencia semántica (`TrendDirection`) y `Sparkline`.
  - Páginas nuevas en `mk-gallery` (`TreeView`, `FileExplorer`, `JsonViewer`, `CodeBlock`, `Timeline`, `ActivityFeed`, `Heatmap`, `Sparkline`, `StatCard`) con snippets y foco forzado.
- **Lote 6 (navegación y disposición)**:
  - `Toolbar` (`toolbar.rs`): selector cápsula con efecto elástico "slime" (`slime_bounds_at`, borde delantero `SWATCH` y trasero con retardo de `80 ms`), orientación horizontal/vertical y navegación con flechas, `Home`/`End` y `Enter`/`Space`.
  - `Breadcrumb` (`breadcrumb.rs`): ruta jerárquica con colapso automático por número visible o ancho (`MeasuredWidth`), elipsis clicable (`BreadcrumbSlot::Ellipsis`) y navegación por teclado.
  - `ScrollArea` (`scroll_area.rs`): barra superpuesta propia (ensanchamiento en hover `6→10 px`, clic en carril y arrastre inmediato), degradados `.fade_edges()` y botón flotante `.to_top()` con retorno suave.
  - `Resizable` (`resizable.rs`) y `SplitView` (`split_view.rs`): paneles divididos horizontales o verticales con arrastre inmediato, restricciones `min_ratio`/`max_ratio`, colapso animado (`ease::SHEET` 320 ms) y control por teclado sobre cada divisor.
  - `Pagination` (`pagination.rs`) y `VirtualList` ampliado (`list.rs`): paginador con ventana y elipsis (`pagination_items`), modo compacto y flechas/`Home`/`End`, más `.enter_from(from_ix, started)` y `.enter_stagger()` en `VirtualList` para animar filas recién insertadas (0 frames en reposo).
  - `StepIndicator` y `Steps` (`steps.rs`): indicador de pasos en 4 disposiciones (`Horizontal`, `Vertical`, `Compact`, `Dots`) con `AnimatedCheck` y conectores animados, más flujo por pasos con transición lateral `step_slide_offset_at`, contador y estado ocupado.
  - `CommandPalette` (`command_palette.rs`): paleta de comandos modal con búsqueda difusa UTF-8 (`fuzzy_match`), resaltado de coincidencias en `StyledText`, `TextField` integrado, resultados en `ScrollArea`, entrada `POP` + `Stagger::MENU`, atajos (`Down`/`Up`/`Home`/`End`/`Enter`/`Esc`) y devolución de foco.
  - Páginas nuevas en `mk-gallery` (`Toolbar`, `Breadcrumb`, `ScrollArea`, `Resizable`, `SplitView`, `Pagination`, `StepIndicator · Steps`, `CommandPalette`) y actualización de `ListRow · VirtualList` con sus snippets y foco forzado.
- **Lote 5 (feedback y estado)**:
  - `Progress` (`progress.rs`): barra y anillo vectoriales (`ProgressKind::{Bar, Ring}`, `ProgressTone::{Accent, Success, Warning, Error}`), modo determinado e indeterminado (`1400 ms`, 0 frames en reposo cuando determinado o bajo movimiento reducido), conviviendo con `DitherMeter`.
  - `Skeleton` (`skeleton.rs`): marcadores de texto, bloque y círculo (`SkeletonKind`, `SkeletonAnimation::{Shimmer, Pulse, None}`) con brillo deslizante en `1400 ms` y 0 frames bajo `None` o movimiento reducido.
  - `SaveStatus` (`save_status.rs`): ciclo completo `SavePhase::{Idle, Dirty, Saving, Saved, Error}` con `AnimatedCheck`, `Spinner`, entrada suave `Enter::Soft` y botón de reintento accesible con teclado.
  - `AsyncState` (`async_state.rs`): transiciones entre `AsyncPhase::{Loading, Ready, Empty, Error}` con medición de altura en `prepaint`, interpolación suave de altura/opacidad en `300 ms` (`ease::SIGNATURE`) y botón de reintento.
  - `FadeIn` (`fade_in.rs`) y `EmptyState` escalonado (`empty_state.rs`): entrada escalonada configurable (`Enter::Rise`/`Pop`/`Soft`, `Stagger`, `.delay()`, auto-montaje una sola vez en `FadeIn`, y `.entered_at()` + `.stagger()` en `EmptyState` sin romper la API previa).
  - `LoadingButton` (`loading_button.rs`): botón multiestado `LoadingState::{Idle, Loading, Success, Error}` con bloqueo durante carga, `AnimatedCheck`, `motion::shake` en error e interpolación de ancho en `250 ms` (`ease::SIGNATURE`).
  - `NumberStepper` (`number_stepper.rs`): selector numérico en cápsula con `RollingText`, botones laterales "de mordida" (`press_squash`), rango/paso configurables y navegación completa por teclado (`ArrowUp`/`ArrowDown`/`ArrowLeft`/`ArrowRight`/`Home`/`End`).
  - Páginas nuevas en `mk-gallery` (`Progress`, `Skeleton`, `SaveStatus`, `AsyncState`, `FadeIn`, `LoadingButton`, `NumberStepper`) y ampliación de `EmptyState`, con sus snippets y foco forzado.
- **Lote 4 (iconos en dos estilos e iconos animados)**:
  - `mk_icons`: soporte para dos estilos mediante `IconSet::{Pixel, Stroke}` (`Pixel` 16×16 `crispEdges` por defecto y `Stroke` 24×24 de trazo estilo web `icons.ts` + Material Symbols), selector global (`icon_set`, `set_icon_set`) y explícito por llamada (`icon_in`, `icon_rotated_in`, `Icon::path_in`), más 43 iconos nuevos hasta alcanzar **95 variantes** en `Icon::ALL` en ambos estilos (`ToTop`, `Grip`, `Mic`, `Sparkle`, `CheckCircle`, `Tune`, `Sun`, `Moon`, `Calendar`, `Bell`, `Heart`, `HeartFilled`, `Home`, `Mail`, `Chat`, `Reply`, `Link`, `Download`, `Upload`, `Share`, `Play`, `Volume`, `VolumeMute`, `Waveform`, `Image`, `Lock`, `Pin`, `Logout`, `User`, `Users`, `Grid`, `Layers`, `Bolt`, `Flag`, `Tag`, `Block`, `Help`, `ZoomIn`, `ZoomOut`, `Sort`, `List`, `Expand`, `Shrink`). Página de iconos en `mk-gallery` actualizada con conmutador Pixel / Trazo en vivo.
  - `AnimatedCheck` (`animated_check.rs`): trazo animado `DrawPath::check` de 300 ms (`ease::SIGNATURE`) que conmuta al icono `Icon::Check` nítido en reposo (0 frames pedidos).
  - `CopyButton` + `CopyFeedback` (`copy_button.rs`): botón de copiar al portapapeles con `AnimatedCheck`, etiqueta opcional, reversión por temporizador async tras 1,5 s (0 frames intermedios), `press_squash`, `state_layer` y teclado.
  - `StatusDot`, `StatusPill` y `StatusTone` (`status.rs`): punto de 8 px con halo de pulso ease-out de 1,6 s solo en estado `Online` activo (0 frames en `Busy`/`Offline`/`Error`, `.pulse(false)` o movimiento reducido) y cápsula de 28 px con detalle separado y flecha interactiva.
  - `Disclosure` y `Accordion` (`disclosure.rs`): cabecera accesible con rotación del chevron de 0°→90° en 250 ms (`ease::SIGNATURE`), medición automática de altura en `prepaint` y despliegue de 320 ms (`ease::SIGNATURE`), más modos `AccordionMode::{Single, Multiple}`.
  - `SidebarToggle` (`sidebar_toggle.rs`): conmutador `SidebarToggleVariant::{Crossfade, Burger}` (`SidebarLeft`↔`Close` en 150 ms `SIGNATURE` por defecto en escritorio, y 3 barras→X en 1,1 s `SIENA` con escalonado de 50 ms en modo web).
  - `NotificationBell` (`notification_bell.rs`): campana circular con `Icon::Bell`, oscilación amortiguada `θ = 14°·e^(-4t)·sin(6πt)` en 900 ms, ondas concéntricas en `canvas`, badge contador (`99+`) con entrada `pop` y burbuja opcional en cristal inverso.
  - Páginas nuevas en `mk-gallery` (`AnimatedCheck · CopyButton`, `Disclosure · Accordion`, `SidebarToggle`, `NotificationBell`) y ampliación de `Status` y `Icon · FileIcon`, con sus snippets y foco forzado.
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
- **MK-1**: la rueda atraviesa `Button`, `GhostButton`, `ListRow`, `Chip`, `Pill`, `Tabs`, `Toggle`, `Checkbox`, `Segmented`, `Toolbar` y demás controles interactivos dentro de un `ScrollArea` (usan `block_mouse_except_scroll` en lugar de `occlude`); siguen bloqueando hover y clic de lo que hay detrás. Los overlays modales (`Dialog`, `Drawer`, `CommandPalette`, `Menu`, `Toast`) no cambian. `passthrough(true)` conserva su significado (tampoco ocluye el hover). Los carriles de la barra de `ScrollArea` tampoco se tragan ya la rueda.
- **MK-1 (corrección)**: un `ScrollArea` en una columna `flex_1` junto a un hermano que ocupa todo el alto dejaba el relleno del viewport fuera del recuadro exterior recortado; su hitbox se cortaba y la rueda no hacía nada. El recuadro exterior mide ahora al menos ese relleno.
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
