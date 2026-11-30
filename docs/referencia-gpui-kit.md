# Referencia: gpui-kit (longbridge) — qué lógica podemos reutilizar

Evaluación de solo lectura de <https://github.com/longbridge/gpui-kit> (antes `gpui-component`; el repo y los
crates se renombraron: `gpui-kit` = umbrella, `gpui-base` = comportamiento sin estilo, `gpui-component` = UI con
estilo). Clon superficial (`--depth 1`, commit `88530860`, 2026-12-01) leído sin compilar ni ejecutar nada. El
clon se borró al terminar. Alcance: **lógica**, no diseño visual.

## 0. Veredicto en cinco líneas

1. **No se puede adoptar como dependencia.** Apunta a `gpui-pre 0.3.15` (snapshot de Zed git republicado, pin
   exacto), no a `gpui 0.2.2`. La API difiere (`Anchor` en vez de `Corner`, `Role`/`aria_*`, `ScrollEvent`,
   `TouchDragEvent`, `TextInputConfiguration`, `FocusHandle::focus(window, cx)`...) y dos versiones de gpui en un
   binario no se pueden mezclar. Además arrastra markdown, html5ever, lsp-types, schemars, jiff, ropey 2 beta,
   rust-i18n, syntect/tree-sitter opcionales y dos `build.rs`.
2. **Licencia Apache-2.0, sin `NOTICE`**: se puede copiar y adaptar código dentro de un proyecto MIT mientras se
   conserve el aviso y se indiquen los cambios (sección 4).
3. **`gpui-base` está diseñado como capa sin estilo** (docs/ARCHITECTURE.md: "Base owns reusable behavior and the
   geometry required to implement it"); sus módulos de lógica casi no tocan su tema. Es lo único cuyo
   desacoplamiento es fácil. `gpui-component` (la capa con estilo) está pegada a su `Theme`, `Icon`, `Size`,
   `rust_i18n` y `PopupMenu`: no vale la pena portarla.
4. **Lo que más rinde** (por orden): `positioner.rs` (voltear y recortar popups en el borde de la ventana),
   `undo_history.rs` + la idea de `undo_manager.rs` (nuestro `TextField` no tiene deshacer), `ToastManager`,
   el algoritmo de `ResizableState`, las escalas y formas de `plot/` (d3), y la aritmética de `calendar.rs`.
5. **Lo que no hay**: búsqueda difusa (la paleta de comandos de ellos solo hace `contains` en minúsculas),
   selector de color 2D (solo sliders HSLA + hex), nada de animación "expresiva" (nuestra capa `mk_ui::motion` va
   por delante), y su `Tree` es básico.

Madurez general: unos 2 960 tests (`#[test]` + `#[gpui::test]`; 1 925 solo en `gpui-base`), CI, usado en
Longbridge Pro. Pero cambia muy rápido (versión 0.12; `release-notes.md` quedó en 0.8.0; el pin de gpui pasó de
0.3.9 a 0.3.15), el repo está claramente mantenido con agentes de IA (`AGENTS.md`, `.claude/`, `docs/superpowers`)
y la cobertura es desigual (calendar 1 test, popup_menu 6, table 7, scrollbar muchos). Tratarlo como **referencia
a verificar**, no como verdad.

## 1. Panorama

### 1.1 Crates

| Crate | Líneas aprox. | Contenido |
|---|---|---|
| `crates/base` (`gpui-base`) | ~156 k | Comportamiento sin estilo: input/textarea/editor (rope), popover/popup/positioner, tooltip/hover card, dialog/sheet, calendar, tree, slider, tabs, toast, resizable, dock, virtual list, scrollbar, motion, plot (d3), markdown/HTML `text`, grid layout, nav stack, questionnaire, a11y |
| `crates/component` (`gpui-component`) | ~124 k | Capa con estilo (shadcn-like): Button, Table/DataTable, List, Menu, Command, Sidebar, Notification, Chart, ColorPicker, Settings, Dock skin, highlighter (tree-sitter/syntect)... |
| `crates/kit` | pequeño | Umbrella: fija `gpui-pre` y reexporta |
| `crates/shell` | | Runtime de extensiones JS (QuickJS) |
| `crates/webview`, `speech`, `assets`, `fps`, `story`, `story-web`, `component-macros` | | Extras |

### 1.2 Patrones de arquitectura

| Tema | Cómo lo hacen | Dónde |
|---|---|---|
| Modelo de estado | Cuatro familias: elementos semánticos sin estado (valor controlado + `on_change`), raíces compuestas, "sistemas con estado" (`Entity<State>`: `InputState`, `CalendarState`, `TreeState`, `ResizableState`, `ToastManager`, `DockArea`...), e infraestructura (Positioner, Scrollbar, AutoScroll). Estado efímero por elemento con `window.use_keyed_state` (el `ElementId` es parte de la API) | `docs/ARCHITECTURE.md` |
| Hook de tema | `gpui_base::Theme` global mínimo (tokens semánticos, colores del scrollbar y del asa del resizable); `gpui-component` lo proyecta al iniciar o cambiar de tema. Los controles de base no se pintan solos | `base/src/theme.rs`, `theme_tokens.rs`; `component/src/theme/` |
| Foco / teclado / acciones | `actions!` + `KeyBinding` por contexto (`"Tree"`, `"PopupMenu"`, `"Command"`, `"GridLayout"`), acciones compartidas (`Confirm`, `Cancel`, `SelectUp/Down/Left/Right`); `init(cx)` registra todo; RTL: Left/Right se invierten | `base/src/actions.rs`, `tree.rs` |
| Element vs view | Estado en entity con `Render` mínimo (`CalendarState` renderiza `Empty`), el elemento `RenderOnce` lee el estado y pasa piezas pre-cableadas (`CalendarItem`, `TreeEntry`) a un callback de render del llamante | `calendar.rs`, `tree.rs` |
| Scroll | Trait `ScrollbarHandle` con adaptadores para `ScrollHandle`, `UniformListScrollHandle`, `ListState`, `VirtualListScrollHandle`; `ScrollableMask` captura la rueda en fase de captura para que los scrolls anidados no se pisen; `ScrollBounce`/`Overscroll` (rubber band) | `scrollbar.rs`, `scrollable_mask.rs`, `overscroll.rs`, `scroll_bounce.rs` |
| Virtualización | `VirtualList` (tamaños distintos por fila/columna, derivada de `uniform_list` de Zed); `Tree` sobre `uniform_list`; la tabla virtualiza filas y columnas | `virtual_list.rs`, `component/src/table/state.rs` |
| Popover / anclado | `Positioner` (lado preferido, **volteo**, alineación, recorte a la ventana con margen, descuenta la sombra de decoración cliente, `boundary` propio, RTL) + `Popup` (mide el disparador en prepaint, lo guarda en estado con clave, pinta en `deferred` el frame siguiente) | `positioner.rs`, `popup.rs`, `popover.rs` |
| Dock / paneles | `PaneTree` (árbol de splits normalizado, edición, reconciliación), `DockArea` con docks laterales, arrastre de pestañas, estado serializable con `version` | `base/src/dock/` (8 673 líneas) |
| Resizable | `ResizableState`: tamaños en px con `size_range`, paneles fijos/ocultos, `transfer_size` entre vecinos, reescalado proporcional al cambiar el contenedor | `base/src/resizable/mod.rs` |
| Input / IME / edición | `InputBaseState` (14 481 líneas) sobre `ropey`: IME completo (`replace_and_mark_text_in_range`, `bounds_for_range`...), multi-cursor, máscaras, validación, auto-cierre de pares, plegado, búsqueda, diagnósticos, LSP | `base/src/input/` (46 861 líneas) |
| Deshacer | `UndoManager` por transacciones con intención (`Typing/Backspace/DeleteForward/Atomic`), coalescencia, IME como una sola transacción, restaura selecciones antes/después. Aparte, `UndoHistory<T>` genérico con agrupación por intervalo y `History<T>` (rastro tipo navegador) | `input/base/undo_manager.rs`, `undo_history.rs`, `history.rs` |
| Selección de texto | `text_selection.rs` (6 153 líneas), `selectable_text.rs`, selección táctil | ya tenemos `mk_ui::selectable` |
| Tablas | `TableState<D: TableDelegate>`: filas y columnas virtualizadas, columnas fijas izq./der., redimensionar (doble clic = ajustar), reordenar, orden, selección fila/columna/celda, `load_more`, encabezados agrupados | `component/src/table/` (5 661 líneas) |
| Árbol | `TreeItem`/`TreeState`: aplanado por profundidad, expandir, `reveal_item`, flechas | `base/src/tree.rs` (911) |
| Calendario | `CalendarState` (jiff): vistas día/mes/año, 1..n meses, rango, `Matcher` de fechas deshabilitadas, teclas WAI-ARIA | `base/src/calendar.rs` (1 213) |
| Selector de color | HSLA por sliders + campo hex (`InputState`) + paleta; sin área 2D ni cuentagotas | `base/src/color_picker.rs` |
| Notificaciones | `ToastManager<I,T>` (ciclo de vida puro) + `ToastStack` (geometría apilada, resortes) y `Notification` con estilo | `toast.rs`, `component/src/notification.rs` |
| Menús | `PopupMenu` como `Entity` con ítems (separador, etiqueta, ítem con check/peligro/deshabilitado, submenú como otra entity), `ContextMenu`, `AppMenuBar`, menús nativos | `component/src/menu/` |
| Tooltips | `TooltipOverlay` por ventana: retardo de aparición, periodo de gracia (si ya hubo uno, el siguiente aparece sin retardo), cancelación por época, animación de cambio entre disparadores; `HoverCardState` con retardos de entrada/salida | `tooltip.rs`, `hover_card.rs` |
| Drag & drop | Arrastre de pestañas del dock con geometría de destino (`DropTarget`, `DropIndicator`), `grid_layout` (arrastrar y redimensionar con colisiones), `AutoScroll` al arrastrar cerca de un borde | `dock/drag.rs`, `grid_layout/`, `auto_scroll.rs` |
| Resaltado de sintaxis | `highlighter/` con tree-sitter (muchos lenguajes por feature) o syntect+two-face (más ligero) | `component/src/highlighter/` (5 620) |
| Movimiento | `motion/{easing,timing,presence,keyframes,sequence,stagger,reveal}` (bezier con overshoot, `linear()`, steps, `Presence`); lee `SPI_GETCLIENTAREAANIMATION` en Windows (`reduce_motion.rs`) | `base/src/motion/` (1 128) |
| Accesibilidad / tests | AccessKit (`.role()`, `aria_*`) y `TestSupportExt` para pruebas de integración sin cabeza | `docs/ACCESSIBILITY-UI-TESTING.md` |
| Extras sin relación con el plan | Markdown/HTML (`text/`, 31 k líneas), LSP, editor de código, WebView, runtime JS, voz, `questionnaire`, `nav_stack` | — |

## 2. Lógica que vale la pena reutilizar

Compatibilidad con gpui 0.2.2 comprobada contra `vendor/gpui/src`: existen `Window::client_inset`,
`window_decorations`, `layout_bounds`, `with_element_offset`, `insert_hitbox`, `use_keyed_state`, `on_next_frame`,
`Context::processor`, `Along`, `IsZero`, `DeferredScrollToItem`, `UTF16Selection`, `PathBuilder`, `ListState`.
**No existen**: `Anchor` (aquí es `Corner`; `Bounds::from_anchor_and_size` es `from_corner_and_size`), `Role` /
`aria_*`, `ScrollEvent` (aquí `ScrollWheelEvent`), `TouchDragEvent`, `OngoingScroll`, `Autocapitalize`,
`TextInputConfiguration`, `App::reduce_motion`. Todo lo que dependa de eso se reescribe.

### 2.1 Positioner: volteo y recorte de popups

- **Qué resuelve**: elegir el lado (`resolve_placement`: lado preferido si cabe, si no el opuesto, si no el que
  tenga más sitio), alinear (`side_origin`: Start/Center/End), recortar a la ventana con margen (`clamp`),
  descontar el marco de decoración cliente (`frame_insets`), `boundary` propio y `on_position(ResolvedPosition)`
  que devuelve el lado final.
- **Archivos**: `crates/base/src/positioner.rs` (921 líneas, 18 tests puros, la parte `resolve*` no usa gpui más
  que tipos geométricos), `popup.rs` (421; medición del disparador en prepaint + `deferred`), `tooltip.rs`
  (`TooltipPositioner`).
- **Madurez**: alta. Lo reutilizan Popup, Tooltip, Select, Combobox y menús; los tests cubren volteo, recorte,
  RTL, tiling y boundary.
- **Debilidad nuestra que arregla**: `mk_ui::popover` fija el lado a mano (`Placement::{BottomStart,..}`) y solo
  usa `anchored().snap_to_window_with_margin(8)`: un `Select` o `Popover` cerca del borde inferior se desplaza
  encima del disparador en vez de abrirse hacia arriba (confirmado: no hay volteo en `popover.rs` ni `select.rs`).
- **Portar a 0.2.2**: `Anchor`→`Corner`, quitar `LayoutDirection` (o fijar LTR), cambiar `from_anchor_and_size`,
  mantener `Position::Absolute` + `with_element_offset`. Tests de la parte pura sin cambios. `on_position` da el
  lado final, que es justo lo que necesita el `morph_rect` desde el disparador (lote 3).
- **Acelera**: `Popover` (corregir), `Tooltip` (flecha según lado), `Menu`, `Select`, `ContextMenu` (dentro del
  viewport), `HoverCard`, `ColorPicker`, `DateRangePicker` (lotes 3 y 9).
- **Esfuerzo**: S–M (1–2 días con los tests).

### 2.2 Deshacer y rehacer

- **Qué resuelve**: `TextField`/`TextArea` no tienen deshacer (no hay ni `undo` ni `Ctrl+Z` en `text_field/`).
- **`undo_history.rs`** (329 líneas, 14 tests, genérico `UndoHistory<T>`, solo depende de `instant`): transacciones
  agrupadas (`start_grouping`/`end_grouping` o `group_interval`), `undo` devuelve los cambios del más nuevo al más
  viejo, `redo` al revés, `max_undos`, `set_ignoring` para no registrar al reproducir. Hay que cambiar un
  `unwrap()` (nuestro lint `unwrap_used`) y `instant::Instant` por `std::time::Instant`.
- **`history.rs`** (283 líneas, 10 tests): rastro tipo navegador (`back`/`forward`, empujar descarta lo
  adelantado). Sirve para navegación de paneles y recientes de la paleta.
- **`input/base/undo_manager.rs`** (601 líneas, 8 tests): la idea valiosa es la **intención** (`Typing`,
  `Backspace`, `DeleteForward`, `Atomic`) para fusionar pulsaciones consecutivas, cortar la fusión con un salto de
  línea o un cambio de intención, tratar **toda una composición IME como una transacción** y guardar las
  selecciones antes/después. No se porta tal cual (depende de `Change` sobre `Rope` y de multi-cursor); se
  reescribe con nuestro `TextBuf` (`Change { range, old, new, sel_before, sel_after }`).
- **Acelera**: `TextField`/`TextArea` (corregir), `TagInput`, `PasswordField`, `ColorField`, `SignaturePad`
  (deshacer), `FilterBuilder`.
- **Esfuerzo**: S (UndoHistory y su cableado, ~1 día) + M (coalescencia por intención e IME, ~2 días).

### 2.3 ToastManager

- **Qué resuelve**: ciclo de vida puro de las notificaciones: `push` (sustituye por id), `dismiss`,
  `dismiss_all`, `advance(now, paused)` con temporizador que **se pausa** (hover/foco) conservando el tiempo
  restante, estados `Starting → Present → Ending → removido`, `visible(limit)` que muestra las más nuevas más las
  que salen.
- **Archivo**: `crates/base/src/toast.rs` líneas ~80–280 (sin dependencias de gpui; 3 tests del manager; el resto
  del archivo es `ToastStack`, acoplado a `Anchor`, `Role`, resortes y `ElementExt`).
- **Acelera**: `Toaster` + `Toast` y `ToastStack` (lotes 3 y 10). La geometría apilada (`stack_geometry...` con
  alturas variables, `ToastMotion::sonner()`: 3 capas, 14 px, escala 5 %) sirve de idea.
- **Esfuerzo**: S (medio día), solo el manager.

### 2.4 Resizable (reparto de tamaños)

- **Qué resuelve**: `transfer_size` (mover espacio entre un receptor y los donantes hasta sus mínimos/máximos,
  paneles fijos solo ceden si tocan el asa), `resize_panel` programático, `insert_panel`/`remove_panel`,
  `adjust_to_container_size` (mantiene proporciones; los fijos no cambian; no reescala si hay paneles sin tamaño
  para evitar un salto de layout), ocultar paneles.
- **Archivos**: `crates/base/src/resizable/mod.rs` (1 363 líneas, 19 tests), `resize_handle.rs` (1 171 líneas,
  10 tests: arrastre, teclado, táctil), `panel.rs`.
- **Acelera**: `Resizable`/`SplitView` (lote 6, P1) y el redimensionado de las zonas de `mk_panels` (hoy no existe).
- **Portar**: la parte de estado depende de `Context`/`Window` solo para `notify`/`emit`; los tipos (`Axis`, `Along`,
  `IsZero`, `Bounds`) existen en 0.2.2. El asa se reescribe con nuestro foco/teclado.
- **Esfuerzo**: M (2–3 días con tests; las asas, a parte).

### 2.5 `plot/`: escalas y formas (portes de d3)

- **Qué resuelve**: `scale::{linear, band, point, ordinal}`, `shape::{line, area, bar, arc, pie, radial_line,
  stack, sankey}` con curvas (`Curve`), más `PathCache` y rejilla/ejes. Son geometría pura más `PathBuilder`.
- **Archivos**: `crates/base/src/plot/` (~4 000 líneas; sankey 1 327 líneas con 12 tests; arc 4, pie 2, band 7,
  point 11, linear 4, ordinal 3). La capa con estilo (`component/src/chart/`) es diseño.
- **Acelera**: `Chart` (línea/área/barras), `PieChart`, `RadarChart`, `SankeyChart`, `RadialMeter`, `Heatmap`
  (escala de banda), `Sparkline` (lotes 7, 8 y 11).
- **Compatibilidad**: `gpui::PathBuilder` existe en nuestro gpui. Quitar `PathCache`/`Window` de las formas para
  que devuelvan puntos o `Path`. Dependencias `num-traits`, `itertools`: reescribir.
- **Licencia añadida**: llevan `// @reference: d3` (d3-scale/d3-shape: ISC; d3-sankey: BSD-3). Son reescrituras en
  Rust, pero si copiamos código conviene citar d3 además de gpui-kit.
- **Esfuerzo**: M para escalas + línea/área/pie/arc (~3–4 días con tests); L para sankey. Mejor portar por pieza
  cuando entre el componente.

### 2.6 Calendario (aritmética y teclado)

- **Qué resuelve**: semanas de 6 filas por mes (`days_in_month`), vistas día/mes/año con páginas de años,
  `Date::{Single, Range}` con `is_in_range`/`is_active`, `Matcher` de fechas deshabilitadas (intervalo, rango,
  predicado), y `handle_key` WAI-ARIA (flechas, Inicio/Fin de semana, RePág/AvPág = mes, Mayús = año, Enter).
- **Archivo**: `crates/base/src/calendar.rs` (1 213 líneas; solo 1 test en este archivo: madurez media).
- **Dependencia nueva**: `jiff` (Rust puro, ligero). No está en nuestro `Cargo.lock`; alternativa: aritmética
  propia o `time`.
- **Acelera**: `Calendar`, `Calendar::range()`, `DateRangePicker`, `DateTimePicker`, `TimeField` (lote 9, L).
- **Esfuerzo**: M (2 días la lógica y su batería de tests, que habría que escribir).

### 2.7 Máscaras de entrada

- **Qué resuelve**: `MaskPattern` (tokens `Digit`, `Letter`, `LetterOrDigit`, `Sep`, `Any`) y normalización de
  números con separadores de miles; validación que revierte la edición inválida, también durante IME.
- **Archivo**: `base/src/input/base/mask_pattern.rs` (737 líneas, 10 tests; casi puro, usa `SharedString`).
- **Acelera**: `OtpInput`, `TimeField`, `NumberStepper`, `ColorField` (lotes 5 y 9).
- **Esfuerzo**: S–M (1–1,5 días).

### 2.8 AutoScroll al arrastrar

- **Qué resuelve**: velocidad de scroll en función de la distancia al borde (`compute_delta`: zona interior 16 px,
  rampa de 80 px, 12–64 px por tick) con tarea en segundo plano que se detiene sola.
- **Archivo**: `base/src/auto_scroll.rs` (155 líneas). Usa `Arc<Mutex>` + `unwrap()` (no pasa nuestros lints);
  reescribir con `cx.spawn` y un `Cell`.
- **Debilidad nuestra que arregla**: seleccionar texto o arrastrar un rango cerca del borde no desplaza (no hay
  nada equivalente en `selectable/` ni en `text_field/`).
- **Acelera**: `TextArea`, `SelectableText`, `SortableList`, `DragRuler`.
- **Esfuerzo**: S (medio día).

### 2.9 Grapheme clusters y límites de palabra

- **Qué resuelve**: nuestro `TextBuf` mueve el cursor por `char` (`prev_boundary` usa `char_indices`), así que un
  emoji con ZWJ, una bandera o una letra con marca combinada se borra/recorre en pedazos. `rope_ext.rs`
  (`next_grapheme_boundary`/`previous_grapheme_boundary` con `GraphemeCursor`) y `text_boundary.rs`
  (`word_range_from_chars`: palabra = alfanumérico, `_`, Latín extendido, cirílico; topes de 128 chars) lo hacen
  bien. `unicode-segmentation` ya está en nuestro `Cargo.lock` (lo trae gpui).
- **Esfuerzo**: S (medio día) — idea, no copia: unas 30 líneas sobre `&str`.

### 2.10 Tooltips y HoverCard: temporización

- **Qué resuelve**: retardo de aparición, **periodo de gracia** (tras ocultar un tooltip, el siguiente aparece sin
  retardo), cancelación por época en tareas (`epoch` + `Task`), `HoverCardState` que cierra solo si ni el
  disparador ni el contenido están bajo el puntero.
- **Archivos**: `base/src/tooltip.rs` (609 líneas, 5 tests), `hover_card.rs`. Hoy usamos `.tooltip()` de gpui, sin
  gracia ni cambio animado entre disparadores.
- **Acelera**: `Tooltip` (S, lote 3), `HoverCard` (M, lote 9), `LinkPreview`.
- **Esfuerzo**: S (idea; se reescribe en ~150 líneas con `cx.spawn_in`, que existe en 0.2.2).

### 2.11 Cursor parpadeante con tiempo de inactividad

- `base/src/input/base/blink_cursor.rs` (621 líneas): `CursorBlink::{steady, blinking(interval),
  with_idle_timeout}` — deja de parpadear tras N segundos sin actividad. Encaja con la regla de 0 % de CPU en
  reposo de motion-kit. Idea (S).

### 2.12 Scroll: modelo del scrollbar y rueda anidada

- `ScrollbarHandle` (trait con adaptadores), modos `Scrolling/Hover/Always`, reglas `wants_visible` y
  `hover_keeps_visible`, pulgar mínimo de 48 px, y sobre todo **`ScrollableMask`**: capturar la rueda en fase de
  captura para que un scroll anidado gane al de fuera, con bloqueo de eje por gesto y encadenado al padre en el
  borde. Es un problema real para listas dentro de paneles con scroll.
- `scrollbar.rs` son 3 397 líneas acopladas a `ScrollEvent`, `TouchDragEvent`, `Anchor` y su tema: **no portar**,
  reimplementar con `ScrollWheelEvent`. Acelera `ScrollArea` (lote 6, P1). Esfuerzo M–L (3–4 días) por reescritura.

### 2.13 Dock / grid layout

- `dock/layout` (1 896 líneas, ~30 tests: `PaneTree` normalizado, edición, builder) y `DockAreaState` serializable
  con `version`. Nuestro `mk_panels` modela zonas, no árboles de splits; hoy no hace falta. **Idea**: si Selachi
  quiere splits anidados persistentes, es la mejor referencia (normalizar al colapsar, fusionar splits del mismo
  eje, esquema serde con versión).
- `grid_layout/layout.rs` (16 tests, aritmética pura en celdas, sin píxeles): empuje por colisión y
  redimensionado con mínimos, esquema serde. Acelera `BentoGrid` (P3). Esfuerzo S–M.

### 2.14 Tabla (DataTable)

- No portar (3 817 líneas de `state.rs`, 7 tests, pegado a `Theme`, `Icon`, `PopupMenu`, `rust_i18n`, a11y).
  **Reutilizar el diseño**: trait `TableDelegate` (`columns_count`, `rows_count`, `column`, `perform_sort`,
  `fit_column`, `render_td`), virtualización 2D (filas con scroll vertical + `visible_scrollable_col_range`),
  columnas fijas a izquierda/derecha, `TableSelection::{Row, Column, Cell}`, `load_more_if_need`, anchos con
  `min/max`, reordenar con `drag_gap_at`. Las funciones puras (`visible_scrollable_col_range` con test,
  `drag_gap_at`, `resize_cols`) son portables en S. Ahorra 1–2 días de los >4 de `DataTable` (L).

### 2.15 Árbol, menú, paleta, color, otros

- **Tree** (`tree.rs`): simple. Cada expandir/contraer reconstruye y clona todas las entradas visibles (`O(n)`);
  Izquierda/Derecha solo expanden/contraen (no saltan al padre/hijo como el patrón WAI-ARIA); no hay casillas
  tri-estado ni búsqueda. Solo vale la idea de `reveal_item`/`ancestor_refs`. Nuestro `TreeView` (L) necesita más.
- **Menu** (`component/src/menu/popup_menu.rs`, 1 990 líneas, 6 tests): modelo de ítems (separador, etiqueta, ítem
  con `checked`/`disabled`/`danger`, submenú como otra `Entity`), `DismissEvent`, flechas con submenús. Idea para
  `Menu`/`ContextMenu`/`DrilldownMenu`; código acoplado a `Icon`, `Size`, `Kbd`, tema y a11y.
- **Command** (`component/src/command/`): el filtro es `to_lowercase().contains(..)` (`item.rs:119-127`). **No hay
  difuso ni letras marcadas**: nada que reutilizar para `CommandPalette` salvo la estructura de grupos.
- **ColorPicker** (`base/src/color_picker.rs`): HSLA por sliders + hex (`InputState`); sin área 2D ni cuentagotas
  y acoplado a `SliderState`/`InputState`. Saltar. (`parse_hex` es trivial.)
- **FocusTrap** (`focus_trap.rs`, 278 líneas): contenedor que cicla Tab dentro de un diálogo; idea para
  `Dialog`/`Drawer` (nuestro `focus.rs` ya maneja Tab).
- **Motion** (`base/src/motion`, 1 128 líneas): nuestro `mk_ui::motion` es más completo (burst, rolling text,
  morph, indicator, draw path). Saltar; solo comparar el solver de cubic-bezier con overshoot.
- **Highlighter, markdown/HTML, editor/LSP, WebView, shell JS, speech, questionnaire, nav_stack**: fuera de alcance.

## 3. Mapa a nuestro plan

| Componente / lote (`docs/inventario-componentes.md`, `plan-de-port.md`) | Qué aporta gpui-kit | Tipo |
|---|---|---|
| Lote 2 `TextField`+`Field`, `TagInput`, `PasswordField`, `ColorField` | Deshacer por transacciones, IME como transacción, grafemas, máscaras, parpadeo con inactividad | (b) + (c) |
| Lote 3 `Popover`, `Select`, `Menu`, `ContextMenu`, `Tooltip` | Positioner (volteo/recorte), tiempos de tooltip, modelo de ítems de menú | (b) + (c) |
| Lote 3 `Toaster`/`Toast` | `ToastManager` | (b) |
| Lote 3 `Dialog`/`Drawer` | Idea de focus trap y capas (overlay vs. hit target) | (c) |
| Lote 6 `Resizable`/`SplitView`, `ScrollArea` | Algoritmo de `ResizableState`; `ScrollbarHandle`, `ScrollableMask` | (b) + (c) |
| Lote 6 `CommandPalette` | Nada de búsqueda; estructura de grupos | (d) / (c) |
| Lote 7 `TreeView`, `FileExplorer`, `JsonViewer` | `reveal_item` | (c) |
| Lote 8 `Chart`, `PieChart`, `RadarChart`, `SankeyChart`, `RadialMeter`, `Sparkline`, `Heatmap` | `plot/` (escalas y formas) | (b) |
| Lote 8 `ColorPicker`/`ColorArea` | Nada | (d) |
| Lote 9 `Calendar`, `DateRangePicker`, `TimeField`, `OtpInput`, `HoverCard` | `calendar.rs`, `mask_pattern.rs`, `hover_card.rs` | (b) + (c) |
| Lote 11 `DataTable`, `EditableTable` | Diseño del delegate y virtualización 2D | (c) |
| `BentoGrid`, `SortableList`, `DragRuler` | `grid_layout/layout.rs`, `AutoScroll` | (b) |
| `mk_panels` (zonas, pestañas) | `dock/layout` solo si se quieren splits persistentes | (c) |

## 4. Licencia

- **Apache-2.0** (`LICENSE-APACHE` en la raíz y en `crates/base/`; `license = "Apache-2.0"` en cada `Cargo.toml`;
  "Copyright 2024 - 2026 Longbridge"). **No hay `NOTICE`**, ni `THIRD_PARTY`, ni cabeceras por archivo (solo
  `text/format/markdown.rs` menciona *Copyright*).
- Copiar o adaptar código a un proyecto MIT es compatible. Obligaciones de la sección 4 de Apache-2.0: entregar
  una copia de la licencia (ya tenemos `vendor/gpui/LICENSE-APACHE`; añadir una para gpui-kit o reutilizar la
  misma), conservar los avisos de derechos del archivo, **marcar los cambios** y no usar sus marcas. Propuesta:
  cabecera por archivo portado
  `// Adapted from longbridge/gpui-kit <ruta> @ <commit>, Apache-2.0, (c) Longbridge. Modified: <qué>.` y una fila
  nueva en `THIRD_PARTY.md`. El archivo portado conserva Apache-2.0 aunque el crate sea MIT.
- Implicaciones extra: `plot/` lleva referencias a d3 (ISC/BSD-3); `virtual_list.rs` cita `uniform_list` de Zed
  (Apache-2.0, ya cubierto); `themes/*.json` (21 temas de terceros: catppuccin, gruvbox...) y los iconos de
  `crates/assets` tienen sus propias licencias: **no copiar**. La documentación de `website/` es CC BY 4.0
  (`LICENSE-DOCS.md`), solo si se copia prosa.
- Solo ideas/algoritmos (sin copiar expresión) no requieren atribución, pero es buena práctica citar la fuente en
  un comentario.

## 5. Recomendación ordenada

**(a) Adoptar como dependencia — NO.**
Motivos: gpui distinto e incompatible (`gpui-pre 0.3.15` frente a `gpui 0.2.2` parcheado: perderíamos el parche de
0 % de CPU, texturas perezosas y medición de texto en flex); dependencias pesadas (markdown, html5ever, lsp-types,
schemars, jiff, ropey 2 beta, `gpui-pre-sum-tree`, rust-i18n) y `build.rs`; versiones semanales con pin exacto;
`gpui-component` pegada a su tema. Reevaluar **solo `gpui-base`** si algún día migramos a un gpui moderno: es la
capa sin estilo y sin tema de su lado, pero seguiría siendo una dependencia de 156 k líneas.

**(b) Portar con atribución, por este orden:**

| # | Módulo | Arregla / acelera | Esfuerzo | Riesgo |
|---|---|---|---|---|
| 1 | `positioner.rs` (+ idea de `popup.rs`) | Popover/Select/Menu/Tooltip se voltean y recortan en el borde; `morph_rect` conoce el lado | S–M, 1–2 d | Bajo: parte pura probada; reescribir `Anchor`→`Corner` |
| 2 | `undo_history.rs` (+ `history.rs`) y la lógica de `undo_manager.rs` | `TextField`/`TextArea` sin deshacer; IME en una transacción | S + M, 3 d | Medio: hay que adaptar a `TextBuf` y probar IME en Windows |
| 3 | `ToastManager` (`toast.rs`) | `Toaster` (pausa por hover, tiempo restante, límite visible) | S, 0,5 d | Bajo |
| 4 | `resizable/mod.rs` (estado) | `Resizable`/`SplitView` y zonas redimensionables | M, 2–3 d | Medio: el asa y el teclado hay que escribirlos |
| 5 | `plot/scale` + `shape::{line,area,arc,pie,stack}`; luego `sankey` | Gráficas del lote 8 | M (3–4 d) / L sankey | Medio: quitar `PathCache`; citar d3 |
| 6 | `calendar.rs` (aritmética + teclado + `Matcher`) | `Calendar`, rango, pickers | M, 2 d | Medio: añade `jiff`; poca cobertura de tests original |
| 7 | `mask_pattern.rs` | `OtpInput`, `TimeField`, `NumberStepper` | S–M, 1–1,5 d | Bajo |
| 8 | `auto_scroll.rs` (`compute_delta`) | Selección y arrastre cerca del borde | S, 0,5 d | Bajo (reescribir sin `Mutex`/`unwrap`) |
| 9 | `grid_layout/layout.rs` | `BentoGrid` | S–M | Bajo, P3 |

**(c) Solo idea o algoritmo:**
- Temporización de tooltips (retardo + gracia + época) y `HoverCardState`.
- `CursorBlink` con tiempo de inactividad (encaja con 0 % de CPU).
- Grafemas y límites de palabra en `TextBuf` (S, usar `unicode-segmentation`, ya en el lock).
- Diseño de `DataTable` (delegate, virtualización 2D, columnas fijas, `fit_column`, `drag_gap_at`).
- `ScrollbarHandle` + `ScrollableMask` (rueda anidada por captura) para `ScrollArea`.
- Modelo de ítems de `PopupMenu`; `FocusTrap`; `PaneTree` normalizado si se quieren splits persistentes;
  `reveal_item` del árbol; separar capa visual y hit target en overlays.
- Estructura de pruebas sin cabeza con entrada de puntero y teclado (su `ACCESSIBILITY-UI-TESTING.md`).

**(d) Saltar:** `CommandPalette` (no hay búsqueda difusa que copiar), `ColorPicker` (sin área 2D), `motion/`
(el nuestro va por delante), markdown/HTML, editor/LSP, highlighter (la app resalta), WebView, runtime JS, voz,
`questionnaire`, `nav_stack`, AccessKit/`Role` (no existe en nuestro gpui), temas y iconos (licencias y diseño).

## 6. Riesgos

- **Deriva de versión de gpui**: cada módulo portado se congela contra 0.2.2; el upstream sigue (0.3.x, API
  distinta). Portar copias pequeñas y con tests propios, no depender de sincronizarlas.
- **Acoplamiento al tema**: `base` es limpio; `component` no. Si algún módulo de `component` entra en la lista,
  descartar o reescribir.
- **Calidad desigual y código asistido por IA**: tests abundantes en positioner/resizable/undo/toast/dock, pocos en
  calendar/menu/table. Revisar cada módulo portado y añadir tests propios antes de fiarse.
- **Atribución**: llevar el registro en `THIRD_PARTY.md` y las cabeceras de archivo; no mezclar prosa CC BY ni
  temas/iconos de terceros.
- **Dependencias colaterales**: `jiff` (calendario) es la única nueva razonable; evitar `ropey`/`sum-tree`/`markdown`.
- **Seguridad de la cadena de suministro**: `gpui-pre` es una republicación de terceros del gpui de Zed (no el
  crate oficial); otro motivo para no depender de él.
