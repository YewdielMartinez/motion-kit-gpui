# Inventario de componentes: motion-kit web → motion-kit-gpui

Clasificación de **todas** las piezas del kit web 0.20.4 (`registry.json`: 117 componentes, 51 recetas,
los controles CSS y los efectos CSS) para portarlas a GPUI. La teoría de fondo está en
`docs/teoria-de-diseno.md`; el orden de trabajo, en `docs/plan-de-port.md`.

**Clases**

- **A · Portar.** Útil en escritorio y factible en gpui. Se da un esbozo de la API de `mk_ui`, el
  componente actual que sustituye o amplía, la complejidad (S ≤ 1 día, M 2–4 días, L > 4 días) y la
  prioridad (1 = la necesitan Selachi u otras apps de escritorio ya; 3 = de catálogo).
- **B · Adaptar.** Tiene sentido en escritorio, pero la forma cambia: otro gesto, otra entrada o sin el
  efecto de navegador. Se dice cuál es el equivalente.
- **C · Saltar.** Es solo web: WebGL, cursor, scroll de página, marketing o comercio, o un medio
  (vídeo, audio) que gpui no reproduce. Se da el motivo. **Que un componente sea casi todo animación no
  es motivo para saltarlo** si la animación se puede portar.

**Portabilidad de la animación** (columna "Anim."):

- **✓**: con la capa de movimiento del lote 1 (`Tween`, `SpringValue`, `stagger`, `press_squash`, `shake`,
  `RollingText`, `SlideIndicator`, `morph_rect`).
- **canvas**: necesita dibujar paths o partículas (`canvas` + `PathBuilder`/`paint_quad`; `Burst`,
  `DrawPath` y `Confetti` del lote 1/4).
- **aprox.**: depende de blur, 3D, filtros o refracción y se aproxima (ver teoría §8.3 y §10).
- **✗**: no se puede portar (shader o medio).

---

## 1. Resumen

| Grupo | Total | A | B | C |
|---|---|---|---|---|
| Componentes (`src/components`) | 117 | 80 | 27 | 10 |
| Controles CSS (`css/controls`) | 10 | 6 | 4 | 0 |
| Recetas (`src/recipes` + 5 de WebGL en `src/gl`) | 51 | 13 | 13 | 25 |
| Efectos CSS (`css/effects`) | 8 | 4 | 2 | 2 |
| **Total** | **186** | **103** | **46** | **37** |

Las primitivas de `src/motion` (`press`, `blurIn`, `blurOut`, `collapse`, `shake`, `ringPulse`,
`burst`, `rollDigits`, `slideIndicator`, `morph*`, `sheet*`, `flow*`, `count*`, `reflow`,
`confetti`...) no son componentes. Se portan **todas**, como capa de movimiento (lote 1, teoría §8.3 y
§8.6).

Componentes de `mk_ui` que ya existen y a qué equivalen en el web: `Button`/`GhostButton`/`IconButton`
(`.mk-button`), `ActionButton` (`.mk-button--primary`, la "acción" de Selachi), `Pill` (pestaña o
`dock-pill`), `TextField`/`TextArea` (`.mk-field`), `Select` (`select`), `Checkbox`/`RadioGroup`
(`.mk-checkbox`, `radio-group`), `Toggle` (`.mk-switch`), `Slider` (`range-slider`),
`SegmentedControl` (`.mk-segmented`), `SwatchRow` (`theme-picker`), `Popover` (`popover`), `Tooltip`
(`tooltip`), `VirtualList` (`virtual-list`), `ListRow`/`RadioRow`, `SettingRow`, `Card`,
`DitherMeter` (`progress`), `Spinner`/`StatusGlyph`, `EmptyState` (`empty-state`), `DropZone`
(`attachment`), `SelectableText`, `FocusCard`.

---

## 2. Componentes (117)

Columnas: **Firma**: la microinteracción que define al componente. **GPUI**: esbozo de la API, y entre
corchetes, el componente de mk_ui que sustituye o amplía. **T**: tamaño. **P**: prioridad.

### 2.1 Acciones y botones

| Componente | Firma (animación y microinteracción) | Clase | GPUI | Anim. | T | P |
|---|---|---|---|---|---|---|
| `loading-button` | Cambia de ancho entre reposo, carga, éxito y error; el spinner entra, el check se dibuja, el error sacude | A | `LoadingButton::new(id, label).state(Idle/Loading/Success/Error)` [amplía `Button`] | ✓ + canvas (check) | M | 1 |
| `hold-confirm` | Relleno que avanza mientras se mantiene pulsado; la etiqueta cambia; check + partículas al completar; retrocede al soltar | A | `HoldButton::new(id, label).hold(Duration).on_confirm(..)` | ✓ + canvas (burst) | M | 2 |
| `like-button` | Corazón que rebota (resorte `press`), `burst` de partículas y contador que rueda | A | `LikeButton::new(id).liked(b).count(n)` | ✓ + canvas | S | 3 |
| `particle-button` | Pulsación elástica y partículas al completar | A | `Button::celebrate()` (usa `Burst`) | canvas | S | 3 |
| `magnetize-button` | Partículas atraídas hacia el botón en hover, liberadas al salir | B | Variante decorativa con partículas en canvas **solo mientras hay hover** | canvas | S | 3 |
| `badge-button` | Insignia con contador que rueda, pop al añadir o quitar | A | `IconButton::badge(n)` [amplía `IconButton`] | ✓ | S | 2 |
| `pill-button` | El fondo se reúne alrededor del icono en hover o foco (la píldora se encoge hacia el icono) | A | `PillButton::new(id, icon, label)`: ancho del fondo con `Tween` | ✓ | S | 2 |
| `fuse-button` | Dos botones se funden en una píldora al confirmar, se dividen en dos opciones o "florecen" contenido como un líquido; carga, progreso, éxito y error | A | `FuseButton::new(id).mode(Fuse/Split/Bloom)` con `morph_rect` + radios con `SpringValue` | ✓ (el gooey, aprox.) | L | 3 |
| `slide-confirm` | Pulgar que se arrastra hasta un umbral, vuelve con resorte; carga, éxito y error | A | `SlideConfirm::new(id, label).on_confirm(..)` (arrastre con ratón + `Enter` mantenido) | ✓ | M | 3 |
| `add-to-cart` | Producto que se empaqueta y vuela en arco al carrito, que rebota y cuenta | C | Comercio electrónico. El vuelo en arco se puede portar, pero no hay caso de uso en escritorio. | ✓ | — | — |

### 2.2 Navegación y estructura

| Componente | Firma | Clase | GPUI | Anim. | T | P |
|---|---|---|---|---|---|---|
| `toolbar` | Selector elástico tipo "slime" que estira la píldora hacia el destino; etiquetas flotantes; flechas | A | `Toolbar::new(id).items(..).selected(i)`: `SlideIndicator` con estiramiento (borde delantero con `SWATCH` y trasero con retardo) | ✓ | M | 1 |
| `nav` | 7 estilos de escritorio con indicador; barra de cristal en móvil | B | `NavRail` / `NavList` con `SlideIndicator` (estilos de escritorio); la barra móvil no se porta [amplía `Pill::full_width`] | ✓ | M | 2 |
| `breadcrumb` | Agrupa los niveles intermedios en "…" cuando falta espacio | A | `Breadcrumb::new(id, segments)` con `MeasuredWidth` | ✓ | S | 1 |
| `pagination` | Elipsis, controles animados, teclado | A | `Pagination::new(id, page, total)` | ✓ | S | 2 |
| `steps` | Flujo por pasos con transición entre pasos (`stepChange`), contador y estado ocupado | A | `Steps::new(id, step, n)`: el contenido nuevo cae como `flowIn` (y −20, 500 ms `FLOW`, 50 ms entre elementos; sin `flowOut` previo: solo se conoce el contenido nuevo) | ✓ | M | 2 |
| `stepper` | Indicadores de pasos (horizontal, vertical, compacto, puntos) con progreso animado | A | `StepIndicator::new(n, current).layout(..)` | ✓ | S | 2 |
| `drilldown-menu` | Menú jerárquico; los niveles entran y salen lateralmente | A | `DrilldownMenu` (sobre `Menu`) | ✓ | M | 2 |
| `branch-nav` | Árbol con raíl y ramas curvas; la línea de acento **se dibuja** hasta el hijo activo; secciones plegables con blur | A | `BranchNav::new(id, tree)`: ramas con `PathBuilder`, trazo activo con `DrawPath` | canvas | M | 2 |
| `morphing-page-dots` | Indicador que se estira entre puntos (como una gota) | A | `PageDots::new(n, i)`: rect con borde delantero y trasero desfasados | ✓ | S | 2 |
| `sticky-header` | La cabecera se compacta al desplazar sin mover el contenido | B | Cabecera de panel que se compacta según el `ScrollHandle` (radio y padding con `PLAYFUL`) | ✓ | S | 3 |
| `scroll-area` | Barras propias: píldora que crece en hover, arrastre inmediato, clic en el carril que desliza, fundidos en los bordes, volver arriba | A | `ScrollArea::new(id).fade_edges().to_top()`: el scroll de gpui con barra propia | ✓ | M | 1 |
| `scroll-island` | Barra que se vuelve isla con la posición y la sección al acercar el puntero | B | Modo `ScrollArea::island()` (posición y sección en una píldora flotante) | ✓ | M | 3 |
| `scroll-preview-dock` | Dock con vistas previas de secciones según el scroll de la página | C | Navegación de página web por secciones con miniaturas | — | — | — |
| `magnify-dock` | Iconos que crecen según la distancia al puntero (estilo macOS), etiqueta flotante, rebote al abrir | B | `Dock` de lanzadores (barra lateral de apps o agentes): tamaño por distancia con `Tween` | ✓ | M | 3 |
| `blob-nav` | El activo vive en un blob líquido que salta con gotas (gooey) | B | Indicador con dos círculos y un puente en `canvas` (metaball aproximado sin filtro) | aprox. | M | 3 |
| `ambient-bar` | Barra de pestañas flotante que toma la luz del contenido de debajo, píldora que se desliza y se arrastra | B | Barra de pestañas flotante con `SlideIndicator` y arrastre; sin el reflejo de luz | ✓ (el brillo, aprox.) | M | 3 |
| `studio-dock` | Dock que se transforma en panel bento con páginas | C | Portfolio de estudio (marketing) | — | — | — |
| `island` | Barra de cristal que se expande en paneles (menú, carrito) | B | `CommandIsland`: barra flotante que crece hasta un panel con `morph_rect` (para la paleta de comandos) | ✓ | L | 3 |
| `resizable-panel` | Divisores que se arrastran, teclado, colapso animado | A | `Resizable::new(id).panes(..)`: arrastre inmediato y colapso con `SHEET` | ✓ | M | 1 |
| `split-view` | Dos áreas con divisor, orientación y tamaño | A | `SplitView` (sobre `Resizable`) | ✓ | S | 1 |
| `bento-grid` | Rejilla con spans, filtros y reordenamiento con Flip | B | `BentoGrid` para paneles de panel de control; Flip con `LAYOUT_REFLOW` | ✓ | M | 3 |
| `not-found` | 404 con ilustración animada | B | Variante de `EmptyState` (ruta o archivo inexistente) | ✓ | S | 3 |

### 2.3 Superficies y overlays

| Componente | Firma | Clase | GPUI | Anim. | T | P |
|---|---|---|---|---|---|---|
| `dialog` | Crece desde su botón (morph FLIP) y vuelve a él; variantes morph, liquid y sheet; arrastrar para cerrar | A | `Dialog::new(id).origin(bounds).variant(Morph/Sheet)` con velo `scrim` (`SIGNATURE`); `Esc` devuelve el foco | ✓ (sin blur) | L | 1 |
| `drawer` | Panel lateral o inferior con `SHEET`, foco atrapado, bloqueo de scroll | A | `Drawer::new(id).side(Left/Right/Bottom)` | ✓ | M | 1 |
| `popover` | Crece desde su botón y queda anclado | A | Corregir `Popover`: `morph_rect` desde el disparador, radio `MD` [sustituye la animación de `Popover`] | ✓ | M | 1 |
| `tooltip` | Aparece al señalar o enfocar, posición automática, flecha | A | Corregir `Tooltip`: flecha 12×6, sombra, `enter(soft)` [amplía] | ✓ | S | 1 |
| `hover-card` | Vista previa por puntero, foco o toque, dentro del viewport, `Esc` | A | `HoverCard::new(id, trigger, content)`: retardo de entrada y salida | ✓ | M | 2 |
| `menu` | Menú anclado a un botón, entrada escalonada (`POP`, 40 ms), teclado | A | `Menu::new(id).items(..)`, que también usa `Select` [sustituye la lista interna de `Select`] | ✓ | M | 1 |
| `context-menu` | Clic derecho, tecla Menú o Shift+F10; dentro del viewport | A | `ContextMenu::attach(el, items)` | ✓ | M | 1 |
| `command-search` | Paleta de comandos (Ctrl K): búsqueda aproximada con letras marcadas, grupos, resultados que entran con `blurIn` | A | `CommandPalette::new(id).origin(..).groups(..)`: crece desde su botón y se pliega al cerrar, fuzzy + letras marcadas, filas nuevas con `blurIn` (lote 2: paridad web) | ✓ | L | 1 |
| `toast` | Pila de notificaciones que sale de un botón; deslizar para descartar | A | `Toaster` (entidad) + `Toast`: baraja del web arriba al centro (asoman 16 px, −5 %, 3 visibles, 5 vivos), hover despliega y pausa, entrada desde `origin` o bajando 12 px, letras que suben, salida 24 px arriba, descarte deslizando arriba 48 px o rueda 80 px (lote 2) | ✓ | M | 1 |
| `notification-stack` | Notificaciones apiladas que se expanden, acciones, descarte con movimiento | A | `ToastStack::expanded(b)` (sobre `Toaster`) | ✓ | M | 2 |
| `image-preview` | Visor en diálogo que crece desde la miniatura, galería, zoom, arrastrar para cerrar | B | Visor de imágenes (gpui `img`): morph desde la miniatura, zoom con rueda; el arrastre para cerrar pasa a `Esc` o clic fuera | ✓ | M | 3 |
| `trailer` | Vídeo en modal | C | gpui no reproduce vídeo | ✗ | — | — |
| `liquid-glass` | Refracción SVG del fondo, modo lente | C | Sin filtros de refracción. Equivalente: superficie de cristal de la teoría §6.3. | ✗ | — | — |
| `cursor` | Cursor de cristal que sigue al puntero | C | Un cursor propio en escritorio molesta y no aporta | — | — | — |
| `glow-card` | Luz radial que sigue al puntero en el relleno y el borde; las vecinas se iluminan por proximidad | B | Tarjeta con brillo que sigue al ratón: gpui solo tiene `linear_gradient`, así que el halo radial va en `canvas` (anillos concéntricos con alfa) y se pinta solo en hover | canvas | S | 3 |
| `fade-content` | Aparece con blur y fundido al entrar en pantalla; hijos escalonados | A | `FadeIn::new(id).stagger(..)` (al montarse o al hacerse visible en un scroll) | ✓ | S | 1 |
| `async-state` | Cargando (esqueleto) → error con reintento, vacío o contenido; fundido de 300 ms y altura que se desliza | A | `AsyncState::new(id, state)`: crossfade + altura con `Tween` | ✓ | M | 1 |
| `skeleton` | Texto, avatar, imagen o tarjeta con pulso o brillo | A | `Skeleton::text(lines)`, `::block(w, h)`: el brillo es un gradiente que se desliza **solo mientras está montado** | ✓ | S | 1 |
| `empty-state` | Ilustración animada, texto y acciones | A | Corregir `EmptyState`: `enter(rise)` escalonado [amplía] | ✓ | S | 2 |

### 2.4 Formularios y entradas

| Componente | Firma | Clase | GPUI | Anim. | T | P |
|---|---|---|---|---|---|---|
| `select` | Abre el `menu` del kit desde el botón; teclado y búsqueda por tecleo | A | Corregir `Select` sobre `Menu` (entrada `POP` + escalonado, filas de 32 con radio 12) | ✓ | M | 1 |
| `multi-select` | Chips + búsqueda + lista con teclado; los chips entran y salen animados | A | `MultiSelect::new(id, options, selected)` | ✓ | M | 2 |
| `tag-input` | Etiquetas con autocompletado y validación (shake); chips animados | A | `TagInput` (sobre `TextField` + `Chip`) | ✓ | M | 2 |
| `input-otp` | Cada cifra cae a su hueco con resorte, el error drena la fila y el éxito funde los huecos | A | `OtpInput::new(id, len)`: caída con `SpringValue` y fusión con `morph_rect` | ✓ | M | 3 |
| `password-strength` | Medidor en cascada, requisitos que se marcan (check que se dibuja), mostrar u ocultar | A | `PasswordField` (sobre `TextField` + barras escalonadas + `DrawPath`) | ✓ + canvas | M | 2 |
| `quantity` | Botones "de mordida" (se hunden hacia el valor), cifra que rueda, límites | A | `NumberStepper::new(id, value).range(..)` con `RollingText` | ✓ | S | 1 |
| `radio-group` | Radios nativos, tarjetas o píldoras con resaltado elástico (`SWATCH`) | A | Corregir `RadioGroup` + `RadioCards` con `SlideIndicator` [amplía] | ✓ | M | 1 |
| `rating-scale` | Escala numérica o de satisfacción con selección animada | A | `RatingScale::new(id, n, value)` | ✓ | S | 3 |
| `star-rating` | Vista previa en cascada en hover y rebote al elegir | A | `StarRating::new(id, value)` (`Icon::Star`/`StarFilled` + `press_squash`) | ✓ | S | 3 |
| `range-slider` | Valor o intervalo, relleno en cápsula, burbuja con la salida formateada | A | Corregir `Slider` + `RangeSlider` (dos pulgares, burbuja en `glass_inverse`) [sustituye `Slider`] | ✓ | M | 1 |
| `bidirectional-slider` | Relleno desde un origen central (volumen o balance), burbuja animada | A | `Slider::origin(0.5)` | ✓ | S | 3 |
| `stretch-slider` | La pista se estira como goma más allá de los extremos y vuelve con rebote; cifras que ruedan | A | `Slider::elastic()`: sobre-arrastre con `SpringValue` | ✓ | M | 3 |
| `equalizer-slider` | Barras de ecualizador que responden al arrastre; cifras animadas | A | `BarSlider::new(id, value, bars)` | ✓ | M | 3 |
| `temperature-slider` | Control con estados (frío o calor) y cifra que rueda | B | Variante de color de `Slider` (gradiente de pista); de dominio | ✓ | S | 3 |
| `color-slider` | Canal de color con pista en degradado y lupa | A | `ColorSlider::new(id, channel, color)` (`linear_gradient` en la pista) | ✓ | M | 2 |
| `color-area` | Saturación y brillo con arrastre, teclado y lupa | A | `ColorArea` (dos gradientes superpuestos) | ✓ | M | 2 |
| `color-field` | Hex, rgb() o hsl() con muestra y validación | A | `ColorField` (sobre `TextField`, `parse_hex` ampliado) | ✓ | S | 2 |
| `color-picker` | Crece desde su muestra: área, tono, opacidad, código, guardados, cuentagotas | A | `ColorPicker` (popover con lo anterior; el cuentagotas solo dentro de la ventana) [amplía `SwatchRow` para el acento de Selachi] | ✓ | L | 2 |
| `theme-picker` | Muestras con selección animada (`SWATCH`) | A | `ThemePicker::new(id, PaletteId)` sobre `Palette::all()` [amplía `SwatchRow`] | ✓ | S | 1 |
| `time-field` | Hora por segmentos con dígitos que ruedan | A | `TimeField` (segmentos + `RollingText`) | ✓ | M | 2 |
| `calendar` | Mes y semana con eventos, días escalonados, deslizamiento al navegar (`WIPE`) | A | `Calendar::new(id, month)` | ✓ | L | 2 |
| `range-calendar` | Rango con vista previa y banda animada | A | `Calendar::range()` | ✓ | M | 2 |
| `date-range-picker` | Inicio y fin por segmentos + calendario de rango que crece desde el botón | A | `DateRangePicker` | ✓ | L | 3 |
| `date-time-picker` | Fecha y hora en un campo, panel con calendario y hora | A | `DateTimePicker` | ✓ | L | 3 |
| `slot-picker` | Día y franjas horarias que se deslizan (reservas) | B | De dominio (citas); se compone con `Calendar` + lista | ✓ | M | 3 |
| `wheel-picker` | Rueda cilíndrica 3D con inercia, arrastre, teclado | A | `WheelPicker`: proyección cilíndrica calculada (y = R·sin θ, escala `cos θ`) + inercia con `SpringValue` | aprox. (3D) | L | 3 |
| `lens-picker` | Anillo de objetivo en arco 3D con profundidad de campo e inercia | B | Arco proyectado en `canvas`; la profundidad de campo (blur) pasa a opacidad | aprox. | L | 3 |
| `attachment` | Arrastrar y soltar, validación, tarjetas con progreso y vista previa | A | `Attachments` (sobre `DropZone` + tarjetas con `DitherMeter`) [amplía `DropZone`] | ✓ | M | 2 |
| `filter-builder` | Condiciones y grupos Y/O; shake si no es válido | A | `FilterBuilder` | ✓ | L | 3 |
| `questionnaire` | Pasos con preguntas, validación y final | B | Composición de `Steps` + `RadioGroup` + `Field` | ✓ | M | 3 |
| `credit-card` | Tarjeta que se rellena, ola de color de la marca, giro 3D al CVC | C | Pago y comercio; no hay caso de uso en escritorio (el giro sería escala X) | aprox. | — | — |
| `signature-pad` | Firma vectorial con deshacer y exportación SVG/PNG | B | `SignaturePad` en `canvas` (ratón o lápiz); export SVG | canvas | M | 3 |
| `rich-text-editor` | Barra de formato, atajos, pegado limpio | B | Necesita un motor de texto enriquecido editable (gpui no lo trae; Zed usa su `editor`). Se adapta como editor Markdown sobre `TextArea` con vista previa. | — | L | 3 |
| `glass-switch` | Pista de cristal, el pulgar se vuelve lente al pulsar, variante sol o luna | B | Variante de `Toggle` con tinte de cristal y pulgar que se estira (sin refracción) | aprox. | M | 3 |

### 2.5 Datos y visualización

| Componente | Firma | Clase | GPUI | Anim. | T | P |
|---|---|---|---|---|---|---|
| `virtual-list` | Solo dibuja lo visible de miles de filas | A | Ya existe `VirtualList` (`uniform_list`); añadir entrada escalonada de filas nuevas [amplía] | ✓ | S | 1 |
| `tree-view` | Nodos expandibles (chevron que gira, altura animada), casillas de tres estados, búsqueda | A | `TreeView::new(id, nodes)` virtualizado; la altura que crece (320 ms) / se pliega (240 ms) se dibuja recortando las filas de la rama y desplazando las de debajo (las filas que solo entrarían en el viewport por el cambio aparecen al terminar) | ✓ | L | 1 |
| `file-explorer` | Árbol + ruta + vistas + acciones | A | `FileExplorer` (sobre `TreeView` + `Breadcrumb` + `FileIcon`) | ✓ | L | 2 |
| `json-viewer` | Nodos expandibles, tipos coloreados, búsqueda, copia | A | `JsonViewer` (sobre `TreeView`) | ✓ | M | 2 |
| `code-block` | Título, lenguaje, números de línea, copiar con confirmación (icono → check) | A | `CodeBlock::new(code).lang(..)` (Geist Mono; el resaltado lo pone la app) | ✓ | M | 1 |
| `data-table` | Orden, filtros, selección, paginación, columnas, reordenar filas; reflow a tarjetas y deslizar en móvil | A | `DataTable` virtualizado; lo móvil (reflow a tarjetas, swipe) se sustituye por menú contextual | ✓ | L | 2 |
| `editable-table` | Edición de celdas, validación, guardado | A | `DataTable::editable()` | ✓ | L | 3 |
| `timeline` | Historial con una línea que **se dibuja** | A | `Timeline::new(items)` con `DrawPath` en la línea | canvas | M | 2 |
| `activity-feed` | Agrupado por día, novedades en vivo que entran | A | `ActivityFeed` (`enter(rise)` en las nuevas) | ✓ | M | 2 |
| `stat-card` | KPI con cifra que cuenta, tendencia y minigráfica | A | `StatCard::new(label, value).trend(..).spark(..)` (`TweenNumber` + `Sparkline`) | ✓ + canvas | M | 2 |
| `chart` | Línea, área y barras (agrupadas o apiladas) con tooltip, teclado y tabla accesible | A | `Chart::line/area/bar(series)` en `canvas`; los trazos entran con `DrawPath` | canvas | L | 2 |
| `chart-tooltip` | Guía, valores por serie, variación, fijado | A | `ChartTooltip` (cristal inverso) | ✓ | S | 2 |
| `pie-chart` | Circular o donut, barrido de entrada, la porción elegida se expande, total animado | A | `PieChart` (arcos con `PathBuilder`) | canvas | M | 3 |
| `radar-chart` | Ejes radiales, áreas, transición de datos | A | `RadarChart` | canvas | M | 3 |
| `radial-chart` | Anillos concéntricos o medidor con extremos redondeados y avance animado | A | `RadialMeter` (cuotas o uso de tokens en Selachi) | canvas | M | 2 |
| `sankey-chart` | Flujos proporcionales, entrada escalonada, selección de recorridos | A | `SankeyChart` (curvas cúbicas en `PathBuilder`) | canvas | L | 3 |
| `heatmap-chart` | Calendario de actividad tipo GitHub con intensidad y tooltips | A | `Heatmap::new(days)` (celdas `paint_quad`) | ✓ | M | 2 |
| `progress` | Barra o anillo, determinado o indeterminado, porcentaje opcional | A | `Progress::bar(v)` / `::ring(v)` / `::indeterminate()` [convive con `DitherMeter`, que es la variante pixel art] | ✓ + canvas (anillo) | S | 1 |
| `save-status` | Sin guardar → guardando (el icono pulsa) → guardado hace X → error con reintento; texto con fundido | A | `SaveStatus::new(state)` (`RollingText`/crossfade) | ✓ | S | 1 |
| `link-preview` | Tarjeta de enlace con miniatura, o enlace que la previsualiza al señalar | B | La app trae los metadatos; el kit solo pinta la tarjeta (sobre `HoverCard`) | ✓ | S | 3 |

### 2.6 Comunicación, voz y medios

| Componente | Firma | Clase | GPUI | Anim. | T | P |
|---|---|---|---|---|---|---|
| `chat` | Burbujas que entran (`enterMessages`), estado de espera, campo que se adapta, scroll al último | B | Selachi ya tiene chat (`ui_chat`). Se portan las piezas: `MessageBubble`, `Composer` (autosize), `TypingDots`, `scroll_to_latest` animado | ✓ | L | 2 |
| `chat-background` | Fondo animado (manchas, aurora, malla, puntos, cuadrícula), grano, energía con el micrófono | B | Solo las variantes estáticas (puntos, cuadrícula, malla fija) en `canvas`: una animación continua de fondo rompe el 0 % de CPU en reposo | canvas | S | 3 |
| `voice-dots` | Puntos que respiran, escuchan, piensan y hablan; siguen el nivel del audio | A | `AgentDots::new(state)`: estado de un agente (pensando o hablando), animado **solo en estados activos** | ✓ | S | 2 |
| `voice-aura` | Campo de color que sube desde el borde y respira con el micrófono | C | Fondo continuo que reacciona al audio y parece un shader; su equivalente de estado es `voice-dots` | aprox. | — | — |
| `ai-mascot` | Gelatina que respira, parpadea, sigue con la mirada y cambia de ánimo | B | Mascota de agente en `canvas` (el tiburón de Selachi); anima solo mientras el agente trabaja o en eventos | canvas | L | 3 |
| `waveform-player` | Reproductor con waveform, búsqueda, velocidad | B | Solo el `Waveform` visual (barras en `canvas`) con progreso; el audio es de la app | canvas | M | 3 |
| `voice-message-bubble` | Mensaje de voz con waveform reproducible | C | Mensajería con audio; sin caso de uso (si hiciera falta, `Waveform` + burbuja) | — | — | — |
| `notification-bell` | La campana oscila al llegar algo, insignia, ondas, mensaje | A | `NotificationBell::new(count)`: oscilación con `rotate` del SVG + ondas en `canvas` | ✓ + canvas | S | 2 |
| `orbit-menu` | Acciones en cruz o círculo alrededor de un botón, con giro, desenfoque y resorte | B | Menú radial (posiciones polares + `SpringValue`); en escritorio va mejor un menú contextual. Se mantiene para lienzos. | ✓ | M | 3 |
| `handwriting-text` | Texto trazado con glifos vectoriales y escritura animada | B | `DrawPath` sobre glifos vectoriales; solo para pantallas de bienvenida | canvas | M | 3 |
| `scratch-card` | Rasca y gana con cubierta metalizada | C | Marketing (cupones) | — | — | — |
| `swipe-actions` | Filas que se deslizan para mostrar acciones; el deslizamiento largo ejecuta la principal | B | Acciones visibles en hover + menú contextual + `Supr`; el arrastre con ratón, opcional | ✓ | M | 3 |

**Recuento por clase** (117): A 80 · B 27 · C 10. Los C son `add-to-cart`, `scroll-preview-dock`,
`studio-dock`, `trailer`, `liquid-glass`, `cursor`, `credit-card`, `voice-aura`, `voice-message-bubble`
y `scratch-card`. Ninguno se salta por ser animación: los motivos son comercio o marketing, medios que
gpui no reproduce (vídeo, audio), refracción o shaders, o un cursor propio.

---

## 3. Controles CSS (`css/controls`, 10)

| Control | Firma | Clase | GPUI | P |
|---|---|---|---|---|
| `button` (`.mk-button`: por defecto, primary, tonal, outlined, text, icon, `sm`/`lg`, roll) | Cápsula 40; capa de estado 8/10 %; squash al pulsar; variante "roll" (el texto rueda y el fondo se invierte en 0,8 s con `QUINT`) | A | Corregir `Button` (§6 n.º 1–4) + `ButtonVariant::{Tonal, Primary, Secondary, Outlined, Text}` + `Button::roll()` | 1 |
| `field` (`.mk-field`) | `surface-4`, radio 16, anillo interior de 2 px en foco; inválido con `error-container` + vibración | A | Corregir `TextField` + nuevo `Field` (etiqueta, ayuda, error) | 1 |
| `switch` (`.mk-switch`) | 52×32, borde de 2 px, el pulgar crece 16 → 24 → 28 con `SIGNATURE` | A | Corregir `Toggle` | 1 |
| `checkbox` (`.mk-checkbox`) | 18, radio 6, el check escala 0 → 1 | A | Corregir `Checkbox` | 1 |
| `chip` (`.mk-chip`: filter, input) | Cápsula 32, capa de estado, botón de quitar de 22 | A | `Chip::filter(selected)` / `Chip::input(on_remove)` (nuevo; hoy hay `Pill::Compact`) | 1 |
| `segmented` (`.mk-segmented`) | Contenedor cápsula `surface-3`, indicador `accent-soft` movido por la receta `tabs` | A | Corregir `SegmentedControl` con `SlideIndicator` | 1 |
| `icon` (`.mk-icon`, Material Symbols) | Ejes de relleno y peso | B | `mk_icons` pixel art (§5); el relleno equivale a pares `Star`/`StarFilled` | — |
| `glass` (`.mk-glass`) | Blur, aro cónico que gira en hover, brillo con `screen`, `scale .95` con el resorte | B | Superficie de cristal de la teoría §6.3 (tinte + borde con gradiente + banda de brillo en hover) | 3 |
| `burger` (`.mk-burger`) | Tres líneas que se pliegan en X (1,1 s, `SIENA`, 50 ms de desfase) | B | `SidebarToggle`: crossfade de dos iconos pixel art (`SidebarLeft` ↔ `Close`) o tres barras `div` animadas | 3 |
| `status` (`.mk-status`) | Píldora con punto verde cuyo halo late, sube 1 px en hover y la flecha avanza 2 px | B | `StatusPill` + `StatusDot` (halo solo mientras está en línea y visible) | 2 |

---

## 4. Recetas (51) y efectos (8)

### 4.1 Recetas

| Receta | Firma | Clase | GPUI / motivo |
|---|---|---|---|
| `tabs` | Indicador deslizante + teclado | A | `Tabs` con `SlideIndicator` (lote 1/2) |
| `pill` | Píldora con escala al interactuar | A | `press_squash` |
| `pop` | Aparición por escala y rebote | A | `enter(Pop)` |
| `flow` | Entrada escalonada con desplazamiento, blur y opacidad | A | `enter(Rise)` + `stagger` |
| `counter` | Cifra que anima los cambios, con formato | A | `TweenNumber` / `RollingText` |
| `slot-text` | Letras que ruedan al cambiar | A | `RollingText::chars()` |
| `details` | `details` animado | A | `Disclosure` / `Accordion` (altura + chevron) |
| `reveal` | Revelado de una superficie desde un punto o elemento | A | `morph_rect` / máscara circular |
| `reflow` | Transición de posición al cambiar la distribución (Flip) | A | `Reflow` (rects anteriores por clave + `LAYOUT_REFLOW`) |
| `sortable` | Listas y kanban reordenables por arrastre o teclado | A | `SortableList` (`on_drag`/`on_drop` de gpui + `SORTABLE_LAND`) |
| `dock-pill` | Indicador con resorte (380/30) que sigue la opción activa | A | `SpringValue` en `SlideIndicator` |
| `drag-ruler` | Regla numérica con arrastre, límites, paso y teclado | A | `DragRuler` (zoom de líneas de tiempo, valores finos) |
| `local-clock` | Hora en vivo, actualizada al cambiar el minuto | A | `LocalClock` (temporizador por minuto, coste despreciable) |
| `words` | Palabras o letras que crecen desde la base | B | Solo para títulos de bienvenida (`enter` por palabra) |
| `mask-text` | Texto que aparece desde una máscara por líneas | B | Recorte por línea (`overflow_hidden`) en bienvenida o vacíos |
| `cascade` | Entrada escalonada de líneas, separadores y bloques | B | `stagger` sobre bloques (onboarding) |
| `text-roll` | Letras que giran como un rodillo | B | `RollingText` en títulos; sin bucle en reposo |
| `fit-text` | Texto de una línea que se ajusta al ancho | B | Utilidad con `MeasuredWidth` (tamaño de fuente calculado) |
| `marquee` | Banda continua | B | Ticker de estado; solo mientras está visible y con contenido nuevo (nunca en reposo) |
| `snap-strip` | Tira con snap, autoplay y pausa | B | Carrusel horizontal sin autoplay (consejos u onboarding) |
| `rotator` | Contenido que rota con autoplay y controles | B | Consejos del día con controles; autoplay solo con la ventana enfocada |
| `card-dock` | Tarjetas apiladas que se despliegan al señalar | B | Pila de notificaciones (`notification-stack`) |
| `spring-cards` | Tarjetas con entrada de resorte que siguen al puntero | B | Entrada con `SpringValue`; sin seguimiento del puntero |
| `radial-menu` | Opciones en arco alrededor de un botón | B | = `orbit-menu` |
| `thumbnail-nav` | Navegador de categorías en cápsula con miniaturas | B | `Toolbar` con iconos |
| `action-button` | Botones dibujados, iconos y etiquetas de cine | B | Ideas de pulsación ya cubiertas por `press_squash` y `DrawPath` |
| `curved-carousel` | Carrusel en arco 3D con inercia | C | Portada; 3D |
| `pile` | Pila de tarjetas giradas que crece al entrar | C | Portada (rotaciones en `div`) |
| `stretch-footer` | Footer que se estira con el scroll | C | Scroll de página |
| `parallax` | Imagen con parallax de scroll | C | Scroll de página |
| `depth-grid` | Rejilla que se reúne desde la profundidad | C | Scroll de página, 3D |
| `frame-zoom` | Marco e imagen que escalan en sentidos opuestos | C | Scroll de página |
| `contrast` | Cabecera que cambia de tono según la sección de debajo | C | Scroll de página |
| `fill-text` | Texto que se rellena con el scroll | C | Scroll de página |
| `ticket-menu` | Menú boleto con recorte | C | Decorativo de marca |
| `infinite-reel` | Reel infinito con inercia | C | Portada |
| `repel-bento` | Bento con repulsión entre tarjetas | C | Portada, puntero |
| `joined-cta` | Tres cápsulas de contacto que se unen | C | Marketing |
| `image-zoom` | Zoom opuesto en hover | C | Portada |
| `font-cycle` | Tipografía variable por carácter | C | Fuente variable por letra (no embebida) |
| `film-hero` | Hero cinematográfico | C | Portada |
| `editorial-reveal` | Composición editorial con entradas | C | Portada |
| `weight-hover` | Peso variable por letra según el puntero | C | Fuente variable, puntero |
| `sticker` | Sticker holográfico que se despega | C | Portada |
| `scroll-dock` | Cápsula de navegación que sube con el scroll | C | Scroll de página |
| `letters` | Letras que crecen en hover o parpadean | C | Portada |
| `particle-hero` (gl) | Partículas en GPU que forman palabras | C | WebGL |
| `liquid-blend` (gl) | Mezcla de imágenes con deformación UV | C | WebGL |
| `matcap` (gl) | Esfera iluminada con matcap | C | WebGL |
| `shader-grain` (gl) | Grano de película con shader | C | WebGL |
| `shader-blur` (gl) | Desenfoque direccional con shader | C | WebGL |

Recuento de recetas: A 13 · B 13 · C 25 (51).

### 4.2 Efectos CSS (`css/effects`)

| Efecto | Clase | GPUI |
|---|---|---|
| `fade` (entradas y salidas) | A | `enter`/`exit` |
| `loading` (puntos, barras) | A | `Spinner`, `Skeleton`, `AgentDots` |
| `success` (check, pulso) | A | `DrawPath` check + `ring_pulse` |
| `anim` (catálogo `animate(el, name)` / `leave`) | A | `enter`/`exit` con nombre |
| `float` (flotación continua) | B | Solo en eventos (una vez), nunca en bucle en reposo |
| `text` (efectos de texto) | B | `RollingText` / fundidos |
| `frost` (cristal esmerilado) | C | `backdrop-filter`; teoría §6.3 |
| `grain` (ruido) | C | Textura animada continua; sin shader |

---

## 5. Iconos

### 5.1 Lo que tiene el kit web

1. **`ICON_PATHS`** (`components/icons.ts` + `MkIcon` en `icon.tsx`): 11 trazos de 24×24
   (`stroke-width: 2`, extremos redondeados), que los componentes dibujan sin depender de la fuente:
   `close`, `expand`, `shrink`, `check`, `alert`, `info`, `send`, `mic`, `sparkle`, `grip`, `toTop`.
2. **Material Symbols Rounded** (`.mk-icon`, ligaduras): unas 100 usadas en componentes y playground.
3. **Estados animados**: check que se dibuja, campana que oscila, corazón con partículas, spinner, punto con
   halo, hamburguesa → X, flecha que avanza en hover, chevron que gira y nivel del micrófono (teoría §9.1).

### 5.2 Estilo en escritorio

`mk_icons` mantiene su línea: **16×16, solo `<rect>`, `crispEdges`, relleno blanco**, teñido con
`text_color`. No se reutiliza la geometría de trazo redondeado del web porque se vería borrosa en una
rejilla de 1 px. Se toma de él **el concepto y el nombre** y se redibuja en píxeles. Las únicas
excepciones vectoriales son los estados animados que necesitan un trazo continuo (check que se dibuja,
anillos), y al terminar se sustituyen por el icono pixel art.

### 5.3 Mapeo web → `mk_icons::Icon`

Existentes hoy: `Agents, Alert, Appearance, Archive, ArrowDown, ArrowUp, ArrowUpRight, Attention, Check,
ChevronDown, ChevronRight, Close, Copy, Delegate, Doctor, Dots, Edit, Files, Folder, FolderMinus,
FolderOpen, FolderPlus, GitBranch, History, Info, Keyboard, Layout, Map, Maximize, Minimize, Node, Note,
Plugin, Plus, Procs, Restore, Review, Search, Send, Settings, SidebarLeft, Snippet, Stage, Star,
StarFilled, Stop, Task, Terminal, Trash, Unstage, Update, Usage` (+ 15 `FileIcon`). `Rotation` da
90/180/270°.

**`ICON_PATHS`:**

| Web | mk_icons | Estado |
|---|---|---|
| `close` | `Close` | existe |
| `check` | `Check` (+ `DrawPath` para el check que se dibuja) | existe |
| `alert` | `Alert` | existe |
| `info` | `Info` | existe |
| `send` | `Send` | existe |
| `expand` / `shrink` | `Maximize` / `Minimize` (en el sentido de ampliar y reducir un panel) | existe (revisar que el dibujo sean flechas diagonales y no los botones de ventana; si no, nuevos `Expand`/`Shrink`) |
| `toTop` | `ArrowUp` + barra → **`ToTop`** | nuevo |
| `grip` | **`Grip`** (6 puntos de 2×2) | nuevo |
| `mic` | **`Mic`** | nuevo |
| `sparkle` | **`Sparkle`** (estrella de 4 puntas) | nuevo |

**Material Symbols más usados:**

| Web | mk_icons | Estado |
|---|---|---|
| `arrow_forward` / `arrow_back` | `ArrowUp` + `Rotation::Deg90` / `Deg270` | existe (rotado) |
| `arrow_upward` / `arrow_downward` | `ArrowUp` / `ArrowDown` | existe |
| `arrow_outward` / `north_east` / `open_in_new` | `ArrowUpRight` | existe |
| `check` / `check_circle` | `Check` / **`CheckCircle`** | existe / nuevo |
| `close` / `cross` | `Close` | existe |
| `add` | `Plus` | existe |
| `delete` | `Trash` | existe |
| `edit` / `edit_note` | `Edit` / `Note` | existe |
| `content_copy` | `Copy` | existe |
| `search` | `Search` | existe |
| `settings` / `tune` | `Settings` / **`Tune`** | existe / nuevo |
| `palette` / `light_mode` / `dark_mode` / `light` / `dark` / `sun` / `moon` / `brightness_*` | `Appearance` / **`Sun`**, **`Moon`** | existe / nuevos |
| `folder` | `Folder` / `FolderOpen` | existe |
| `description` | `FileIcon::Generic` | existe |
| `expand_more` | `ChevronDown` | existe |
| `more_vert` | `Dots` + `Rotation::Deg90` | existe (rotado) |
| `schedule` / `event` / `calendar_month` | `History` / **`Calendar`** | existe / nuevo |
| `notifications` | **`Bell`** (+ `NotificationBell` animado) | nuevo |
| `favorite` | **`Heart`**, **`HeartFilled`** | nuevos |
| `star` | `Star` / `StarFilled` | existe |
| `home` | **`Home`** | nuevo |
| `mail` / `sms` / `chat_bubble` / `reply` / `reply_all` | **`Mail`**, **`Chat`**, **`Reply`** | nuevos |
| `link` | **`Link`** | nuevo |
| `download` / `upload` / `ios_share` / `share` | **`Download`**, **`Upload`**, **`Share`** | nuevos |
| `play_arrow` / `play_circle` / `replay` / `restart_alt` / `refresh` | **`Play`** / `Update` (refrescar) | nuevo / existe |
| `volume_up` / `volume_mute` / `graphic_eq` / `music_note` | **`Volume`**, **`VolumeMute`**, **`Waveform`** | nuevos |
| `image` / `photo_library` / `video_library` | `FileIcon::Image` / **`Image`** | existe / nuevo |
| `lock` | `FileIcon::Lock` → **`Lock`** de UI | nuevo |
| `push_pin` | **`Pin`** | nuevo |
| `drag_indicator` | **`Grip`** | nuevo |
| `logout` | **`Logout`** | nuevo |
| `person` / `group` / `groups` | **`User`**, **`Users`** | nuevos |
| `account_tree` | `GitBranch` (o **`Tree`**) | existe |
| `apps` / `grid_view` / `layers` | `Layout` / **`Grid`** / **`Layers`** | existe / nuevos |
| `bolt` / `rocket_launch` | **`Bolt`** | nuevo |
| `flag` / `sell` / `block` / `help` / `error` | **`Flag`**, **`Tag`**, **`Block`**, **`Help`** / `Attention` | nuevos / existe |
| `zoom_in` / `text_increase` / `text_decrease` | **`ZoomIn`**, **`ZoomOut`** | nuevos |
| `sort` / `sort_by_alpha` / `format_list_bulleted` / `checklist` | **`Sort`**, **`List`** / `Task` | nuevos / existe |
| `credit_card`, `shopping_bag`, `receipt_long`, `water_drop`, `touch_app`, `swipe_right`, `route`, `explore`, `devices`, `highlight`, `match_case`, `join_inner`, `blur_on`, `mic` | — | de componentes C o de demos; no se dibujan salvo que un componente A los necesite (`mic` → `Mic`) |

Total: **unos 35 iconos nuevos** en la línea pixel art (lote 4) para cubrir los componentes A. Antes de
dibujarlos hay que **confirmar el estilo con el usuario**: en memoria consta que los SVG los hace ahora
Claude, 16 px y rect only.

### 5.4 Iconos animados (componentes `mk_ui`, lote 4)

| Componente | Base | Animación |
|---|---|---|
| `AnimatedCheck` | `DrawPath` (trazo de 2 px) | trazo 0 → 1 en 350 ms (`WIPE`) tras 50 ms (`loading-button/engine.ts:124`); queda el trazo en reposo |
| `NotificationBell` | `Icon::Bell` | `rotate` amortiguado (14°, 900 ms) + onda en `canvas` + insignia `pop` |
| `LikeHeart` | `Icon::Heart`/`HeartFilled` | tamaño con `spring::PRESS` + `Burst` |
| `StatusDot` | quad redondo | halo con opacidad 0,6 → 0 y ×2,6 en 1,6 s, solo en línea y visible |
| `SidebarToggle` | `SidebarLeft` ↔ `Close` | crossfade de 150 ms (o tres barras con `rotate`) |
| `Chevron` | `ChevronRight` | `rotate` 0 → 90° en 250 ms |
| `Spinner` (existe) | dither | + variante de 8 segmentos por pasos |
| `CopyButton` | `Copy` → `Check` | la marca entra con escala .4 → 1 (400 ms `POP`), colores invertidos, ancho con `PLAYFUL` 450 ms; vuelve a los 2 s (`FEEDBACK_MS`) |

---

## 6. Desviaciones de mk_ui actual (lista de arreglos)

La lista completa y razonada está en la teoría §12. En resumen:

1. Botones: radio 10 → cápsula; alturas 28/32/40; `sm` con radio 12.
2. Pulsación: el hundido o la opacidad 0,88 pasan a squash `.95/.90` con `CLICK` 500 ms + capa del 10 %.
3. Hover: un `surface_N` elegido a mano pasa a capa de estado al 8 %.
4. Deshabilitado: 0,4/0,5 → 0,38 (`DISABLED_OPACITY`).
5. Pestañas y segmentados: cápsula + indicador que viaja con `SWATCH` 450 ms.
6. Toggle: 36×20 sin animación → 40×24, el pulgar crece y se mueve con `Tween`.
7. Checkbox: 20 → 18; check que entra (escala o trazo); relleno `accent`.
8. Campo: radio 12–16, anillo interior de 2 px, estado inválido con `error_soft` + vibración.
9. Select: lista sobre `Menu` con entrada `POP` y escalonado.
10. Popover: crece desde el disparador (`morph_rect`), radio 16.
11. Tooltip: flecha, sombra y fundido.
12. Slider: burbuja con cifras que ruedan; pista en cápsula.
13. Duraciones: transiciones de estado a 450 ms y superficies a 300–350 ms.
14. Sombras: `tokens::shadow` mediante `elevation::shadow`.
15. EmptyState: entrada escalonada.
16. Selección activa: gris frente a `accent_soft` (decisión, teoría §2.3).
17. Anillo de foco en claro (decisión, teoría §7).

---

## 7. Comprobación del recuento

Las cifras de §1 se han contado sobre las tablas de este documento con un script (cada fila con su clase,
sin duplicados, y las 117 carpetas de `src/components` presentes). Se ha comprobado contra `registry.json` (`kind`: 117 `component`, 51 `recipe`, 1 `controls`, 1
`effects`) y contra los directorios `src/components` (117 carpetas + `icon.tsx` + `icons.ts` = las 119
entradas que mencionaba el encargo), `src/recipes` (46) y `src/gl` (5).

## Adiciones desde Selachi (MK-1)

Piezas que no vienen del motion-kit web: las pidió una app de escritorio que montaba versiones caseras.

| Pieza | Para qué | API | Notas |
|---|---|---|---|
| `Badge` | Etiqueta estática (contadores, estados), sin foco ni ratón | `Badge::new(&theme, "47").tone(BadgeTone::Success).size(BadgeSize::Sm).dot(true).mono(true)` | `Chip` es interactivo de 32 px y `StatusPill` un disparador; esto no |
| `SectionHeader` | Cabecera plegable compacta (28 px) de secciones de una barra lateral | `SectionHeader::new(id, &theme, "Proyectos").open(b).count(n).action(el).on_toggle(f)` | Solo la cabecera; las acciones salen al pasar el ratón |
| `Scrollbar` | La barra de `ScrollArea` suelta, para cualquier caja con un `ScrollHandle` | `Scrollbar::new(id, &theme, handle)` | `VirtualList` la usa (`.scrollbar(bool)`) |
| `ScrollArea` teclado | AvPág/RePág/Inicio/Fin/flechas con foco | `.keyboard(true)`, `.tab_stop(true)`, `.track_focus(&h)`, `scroll_by_key`, `key_scroll_target` | Anillo interior tras teclado |
| `ReflowList` | `reflow` de alto nivel: añadir, quitar (con salida), reordenar; listas y pestañas | `ReflowList::new(id).horizontal().render(claves, closure)` / `.items(..)` | Antes `reflow` solo tenía entrada y movimiento |
| `ContextMenuHandle` | Abrir el mismo `ContextMenu` desde un botón «⋯» | `ContextMenu::handle(&h)`; `h.toggle_below(bounds, window)` | Sin submenús todavía |
| `CommandPalette` anclada | Popover bajo un botón en vez de modal centrado | `.anchor_to(bounds).placement(..).width(..).scrim(bool)` | Crece desde el botón |
| `CommandPalette` externa | Filas ya filtradas, sin volver a filtrar | `.filtered_externally(true)`, `CommandItem::match_positions` | Orden del llamador |
| Rueda en controles | `Button`, `GhostButton`, `ListRow`, `Chip`, `Pill`, `Tabs`... ya no se tragan la rueda | `block_mouse_except_scroll`; `Button::passthrough` / `GhostButton::passthrough` | Los overlays modales siguen ocluyendo todo |
