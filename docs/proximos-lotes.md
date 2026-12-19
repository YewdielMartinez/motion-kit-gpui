# Próximos componentes por migrar (plan del 2026-12-03)

Componentes web (`motion-kit/packages/motion-kit/src/components/*`) que aún no tienen versión en `mk_ui`.
Las rutas `archivo:línea` son relativas a `motion-kit/packages/motion-kit/src/`. Regla del usuario: todo
como el web; lo que GPUI no puede (blur, clip-path) se compensa con opacidad / tamaño y se documenta.

Ya cubiertos con otro nombre: `stepper` (StepIndicator), `quantity` (NumberStepper), `range-slider`,
`command-search` (CommandPalette), `radio-group` (+RadioCards), `fade-content` (FadeIn),
`resizable-panel`, `virtual-list`, `radial-chart` (RadialMeter), `heatmap-chart`.

## Estado (2026-12-07)

- **Primitivas 1–6 hechas**: `motion::FlowIn` (`flow_in.rs`), `motion::chips` (`chips.rs`), `segment_field.rs`, `dates.rs`,
  curvas GSAP exactas `elastic_out` / `back_out` / `ELASTIC_WEB` (`motion/gsap_curves.rs`), `motion::HoverIntent`
  (Tooltip ya lo usa). Hallazgo: el token CSS `ease::ELASTIC` **no** es `elastic.out(1, .45)` de GSAP (pico ≈1.03 frente a
  ≈1.237); NotificationBell y Toolbar ya usan la curva GSAP.
- **Lote 9 hecho**: MultiSelect, TagInput (con `combo_panel.rs` compartido), TimeField, Calendar, RangeCalendar, HoverCard,
  PasswordField, Attachments, con página en la galería. Sin probar a mano con ratón/teclado (solo tests de gpui).
- Paridad revisada además: Progress (`bar`/`ring` en 0–100 como el web; `bar_ratio`/`ring_ratio` para 0–1), Chip,
  Disclosure/Accordion, StepIndicator/Steps (flowOut).
- **Lote 10 hecho**: DataTable, DrilldownMenu, PageDots, NotificationStack, BranchNav, BadgeButton (componente aparte;
  `IconButton::badge` se queda como extra), DateRangePicker, AgentDots, con página en la galería. Sin probar a mano.
  Faltan en DataTable: vista en tarjetas (`reflow`), deslizar acciones, asa de arrastre, demo «Combinada» y el panel
  `filter-builder` (hoy filtro «contiene» por columna). PageDots sin flechas RTL.
- **Lote 11 hecho**: HoldButton, SlideConfirm, LikeButton, `Button::celebrate`, StarRating, RatingScale,
  `Slider::origin` + BidirectionalSlider (componente aparte: el web es muy distinto del Slider), BarSlider, PillButton,
  PieChart, RadarChart, con página en la galería. Sin probar a mano.
- **Lote 12 hecho** (fuera del plan, pedido por el usuario): arreglos visuales del lote 11 (textos partidos en
  SlideConfirm/HoldButton, pistas de BidirectionalSlider/BarSlider, relleno redondeado, burbuja oculta en reposo,
  leyenda de StarRating, centro del donut) y componentes de IA: Chat, ChatBackground (6 variantes, 5 presets,
  energía, busy), VoiceAura, WaveformPlayer, VoiceMessageBubble y AiMascot (jelly/blob, 8 estados). La página
  `chat` monta ChatBackground + VoiceAura + Chat como la demo web. Sin audio real (nivel/posición los da la app);
  degradados radiales y blur aproximados con anillos. Fondos vivos animan mientras se ven (excepción documentada).
  Sin probar a mano.
- **Lote 13 hecho** (pedido por el usuario): Chat y ChatBackground iguales al web y personalizables del todo.
  `Theme.palette` + `Theme::m3_roles()` (los temas a mano usan los roles `oled`, que es lo que pinta el sitio web);
  ChatBackground con todas las opciones del web (`paused`, `color(slot)`, `saturate`, `opacity`, `lean`, patrón,
  `surface`, duraciones), transiciones en vivo, `ChatBackgroundOptions`/`resolved()`, degradado radial con rampa CSS
  compuesta (64 anillos) y matriz `saturate` de Filter Effects; `busy(false)` vuelve a la energía de la app.
  Chat con `ChatColors` (16 colores) y `ChatMetrics` (14 medidas), `set_colors`/`set_metrics` en vivo, flecha de
  enviar del web, `add_styled`. Páginas `chat` y `chat-background` con panel «Personalizar» (todas las opciones,
  presets de tema, «Restablecer») y `pages/customize.rs` reutilizable. Pendiente: grano con textura de ruido real
  (necesita el crate `image`) y fundido al cambiar de variante. Sin probar a mano.
- Siguiente: probar a mano la galería (sobre todo lote 12) y decidir el siguiente plan (huecos de DataTable, PageDots RTL).

## Primitivas que hay que portar antes

1. **Presets `flowIn`**: `flowInMenu` / `flowInForm` / `flowInPalette` (`motion/entrances.ts:9-18`):
   escala de partida, orden inverso, sin blur → opacidad. La entrada de ítems del lote 2 de paridad
   (overlay) cubre `flowInMenu`; generalizarla.
2. **Módulo de chips** (`core/chips.ts`): entra con pop (escala 0,6→1, 0,3 s, `POP`, 40 ms;
   `core/chips.ts:135`), los que quedan con FLIP 0,62 s `LAYOUT_REFLOW` (`:133`), sale escala 0,8 en
   0,22 s `power2.in` (`:105-108`). Sobre `motion::ReflowState`.
3. **Campo segmentado** (`core/segment-field.ts`): cifras con `rollDigits` 0,28 s (`:152`), píldora
   0,35 s `SWATCH` (`:205`), fundido 0,15 s (`:204`, `:344`).
4. **Fechas** (`core/dates.ts`, `core/date-range.ts`).
5. **Curvas GSAP**: `elastic.out(1, .45)` (= `EASE.elastic`, `core/gsap.ts:9`), `elastic.out(1, .4/.35)`,
   `back.out(3)`. Comprobar que `ease::ELASTIC` equivale a la de GSAP.
6. **Intención de hover** con retardo de apertura y de cierre: generalizar el temporizador del Tooltip.

## Lote 9: formularios

| Componente | T | Firma de movimiento | Depende de |
|---|---|---|---|
| MultiSelect | M | `shake(field)` al llegar al máximo (`multi-select/engine.ts:229`); chips (primitiva 2); anillo 0,2 s (`multi-select.css:26`) | Chip, Select/Menu, TextField, chips |
| TagInput | M | chips; `shake` al rechazar (`tag-input/engine.ts:219`) + error | TextField, chips |
| TimeField | M | campo segmentado (primitiva 3) + `shake` si es inválido | RollingText, SlideIndicator |
| Calendar | L | mes viejo x −30 en 0,12 s `power1.in`, nuevo x 30→0 en 0,25 s `power2.out` con 0,1 s de retraso (`calendar/engine.ts:77-80`, `:287-288`); primera carga `flowIn` de días a 5 ms y eventos a 20 ms (`:81-82`); celdas 0,3 s `NAV_MOVE` (`calendar.css:33`) | fechas, stagger |
| Calendar::range | M | barrido por día 0,22 s, 12 ms, ≤ 0,35 s `WIPE` (`range-calendar/engine.ts:55`, `:244-246`); día pulsado 0,6→1 0,3 s `POP` (`:227`); `shake(button, 3)` en día inválido (`:265`) | Calendar |
| HoverCard | M | abre a 120 ms, cierra a 140 ms (`hover-card/engine.ts:40-41`); entra escala 0,7→1, y 8, 0,3 s `(.1,.8,0,1.1)`; sale escala 0,3, 0,22 s `(.4,0,1,1)` (`hover-card.css:10-22`); con teclado sin animación; cristal inverso | positioner, morph de Popover, intención de hover |
| PasswordField | M | barras `scaleX` 0→1 0,35 s `SWATCH` cada 70 ms, bajan 0,2 s `power2.in` cada 40 ms (`password-strength/engine.ts:146-147`); etiqueta en fundido cruzado (`:155-159`); check que se dibuja en 0,35 s (`:168`); ojo 0,7→1 0,35 s `CLICK` (`:193`) | TextField, DrawPath, Stagger |
| Attachments | M | filas `blurIn` (`attachment/engine.ts:369`); quitar = `blurOut` izquierda (x −64, 0,5 s `power2.out`, `motion/micro.ts:67-75`) + `collapse` a los 0,18 s (`:324`); `shake(drop)` al rechazar (`:370`) | DropZone, Progress, exit(Left), collapse |

## Lote 10: datos y navegación

| Componente | T | Firma de movimiento | Depende de |
|---|---|---|---|
| DataTable (virtualizada) | L | filas FLIP 0,62 s y entrada 0,3 s con 0,1 s de retraso (`data-table/engine.ts:965-972`); casilla 0,8→1 0,35 s `CLICK`, check 0,3 s `WIPE` (`:673-675`); barra de acciones y −8 0,35 s pop (`:936`); contador `rollDigits` 0,3 (`:921`); menús de columna `flowInMenu` | VirtualList, Checkbox, Pagination, Menu, Reflow, RollingText |
| DrilldownMenu | M | nivel x ±28 0,36 s `SIGNATURE`; hijos x ±12 cada 35 ms `SWATCH_LIGHT`; altura 0,36 s (`drilldown-menu/engine.ts:227-232`); resaltado 0,35 s `SWATCH` (`:130`) | Menu, Breadcrumb, SlideIndicator |
| NotificationStack | M | baraja: escala `max(.84, 1−i·.045)` 0,45 s `SWATCH` (`notification-stack/engine.ts:141`); altura 0,4 s `SIGNATURE` (`:147`); sale y −18, escala 0,94, 0,23 s `CLOSE` (`:181`); auto-cierre a los 6 s (`:104`) | ToastManager, RollingText |
| BranchNav (canvas) | M | marca por el raíl ≥ 0,3 s (400 ms por defecto) `SWATCH` (`branch-nav/engine.ts:586-587`); icono a escala 1,22 en 0,12 s y vuelta en 0,45 s `CLICK` (`:609-610`) | DrawPath, TreeView, collapse |
| IconButton::badge | S | `rollDigits` 0,34; aparece desde escala 0,35 / y 7 en 0,5 s pop (`badge-button/engine.ts:71-72`) | RollingText (también para NotificationBell) |
| PageDots | S | estirado 0,18 s `WIPE` con `scaleY` 0,68, luego 0,48 s `SWATCH` desde 0,13 s (`morphing-page-dots/engine.ts:68-69`) | — |
| DateRangePicker | L | panel con `flowInMenu` (`date-range-picker/engine.ts:289`) | lote 9 (Calendar::range, campo segmentado) |
| AgentDots (voice-dots) | S–M | resorte por punto (rigidez 0,5 al subir / 0,18 al bajar, amortiguación 0,6; `voice-dots/engine.ts:156-158`) solo mientras está activo | SpringValue |

## Lote 11: botones expresivos y gráficas (decorativo)

HoldButton (relleno 1200 ms `power1.in` y escala 0,96; vuelve 0,5 s `SWATCH`; `burst` al completar;
`hold-confirm/engine.ts:41,136-149`), SlideConfirm (umbral 0,9, vuelve con `SWATCH`, éxito 0,6 s
`WIPE`; `slide-confirm/engine.ts:104,237,299`), LikeButton (escala 0,7 en 0,12 s, relleno con pop,
`ELASTIC` de 0,9 s, `burst` de 7 a 30 px, `rollDigits` 0,4; `like-button/engine.ts:103-119`),
StarRating (1,45 y −12° → 1 en 0,8 s `ELASTIC`, las anteriores con `back.out(3)` cada 30 ms, `burst`
de 6; `star-rating/engine.ts:166-168`; el giro se aproxima), RatingScale (`rating-scale/engine.ts:44-45`),
PillButton (fondo que se ensancha 0,5 s `SWATCH`, `pill-button.css:41`), Button::celebrate (`burst`
sin anillo, tamaño 5, `particle-button/engine.ts:40`), Slider::origin (`elastic.out(1,.4)` 0,5 s,
`bidirectional-slider/engine.ts:175,186`), BarSlider (`equalizer-slider/engine.ts:28`), PieChart
(barrido 0,9 s `SIGNATURE`, porción 0,6 s `SWATCH`; `pie-chart/engine.ts:210-224`) y RadarChart
(0,6 s `SWATCH`, `radar-chart/engine.ts:247`).

Para después: Sankey, FilterBuilder, EditableTable, DateTimePicker, WheelPicker, FuseButton, OtpInput,
StretchSlider y los de clase B (nav, sticky-header, scroll-island, magnify-dock, image-preview,
glow-card, signature-pad, rich-text-editor, glass-switch, chat, swipe-actions…). Clase C (no se
portan): add-to-cart, scroll-preview-dock, studio-dock, trailer, liquid-glass, cursor, credit-card,
voice-aura, voice-message-bubble, scratch-card.

## Desajustes de documentación detectados

- `AGENTS.md` «Estado (2026-11-30)» dice que el siguiente es el lote 2; en `mk_ui` ya existen las
  piezas de los lotes 2–8, y la galería tiene 74 páginas, no 22.
- `plan-de-port.md`: solo el lote 1 dice «hecho»; el lote 9 pide `RadioCards`, que ya existe.
- Inventario §1 desfasado. Prometidos y no hechos: `IconButton::badge`, `Button::celebrate`,
  `Slider::origin`, `Attachments`, `ToastStack::expanded`. Attachment, star-rating, rating-scale y
  particle-button no tienen lote en el plan (aquí se asignan a los lotes 9 y 11).
- Dialog omite `pushUnderlay` y `attachDragDismiss` (anotado en `dialog.rs`, no en el inventario).
