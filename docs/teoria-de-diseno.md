# Teoría de diseño de motion-kit, traducida a GPUI

Este documento destila la línea de diseño del **motion-kit web** (`@yewdiel21/motion-kit` 0.20.4) y la
traduce a **motion-kit-gpui** (Rust + GPUI, escritorio Windows). Para cada token da el valor web y su
equivalente en `mk_theme`. Si algo del web no tiene sentido en una app nativa, se explica y se da la
alternativa de escritorio.

Fuentes consultadas: `DESIGN.md`, `AGENTS.md`, `README.md`, `docs/specs/*.md`,
`packages/motion-kit/src/css/{tokens,base,states,default-theme,fonts}.css`, `css/themes/*.css`,
`css/controls/*.css` y su README, `src/core/{gsap,timing,curves,physics-spring}.ts`, `src/motion/*.ts`,
`src/theme/presets.ts`, `registry.json`, las páginas publicadas `motion-kit-playground.vercel.app/` y
`/design/`, y el uso real en `selachi-landing` (tema `oled` con acento `#00AAFF`).

Los valores numéricos no se copian a mano: `scripts/gen-themes.mjs` los lee del repo web y genera
`crates/mk_theme/src/tokens.rs`. Ver [Generador](#11-generador-de-tokens).

---

## 1. Principios

| # | Principio web | Qué significa en GPUI |
|---|---|---|
| 1 | **Superficies tonales neutras, acento con propósito.** La interfaz descansa en cinco tonos de superficie y contornos suaves. El acento solo aparece donde comunica estado activo, selección, progreso, foco o confirmación. Nunca es decoración. | Igual. Las zonas se separan por tono (`bg` → `surface_0..4`). El acento (`colors.accent`) se usa para foco, progreso, medidores y la selección. |
| 2 | **Píldoras para selección y acción.** Pestañas, segmentados, chips, docks y botones principales son cápsulas (`999px`) con un indicador que se desliza. | `Radius::FULL` (gpui recorta el radio a la mitad del lado corto, así que 999 da una cápsula). El indicador se desliza con `ease::SIGNATURE` en 450 ms, como `slideIndicator` (ver §8). |
| 3 | **Ningún componente está terminado sin respuesta física.** Squash al pulsar, rebote al seleccionar, blur al entrar y salir, cifras que ruedan, sacudida en los errores. | La regla se mantiene: un componente sin hover, press, foco y transición de estado no está terminado. gpui no tiene `transform` ni `filter: blur` en `div`, así que cada efecto lleva su traducción (§8.3). |
| 4 | **Control inmediato e interrumpible.** Al arrastrar, el valor responde en el mismo frame. Ninguna animación bloquea un control y cualquiera se puede interrumpir. | El estado del modelo cambia al instante y la animación solo pinta. Una animación nueva parte del valor pintado en ese momento, no del inicio (tween retargetable, §8.4). |
| 5 | **Proyección 3D auténtica** (wheel-picker, carrusel curvo). | No hay 3D en gpui. Se proyecta a mano: posición `y = R·sin θ`, escala `cos θ` y opacidad por fila, con alturas calculadas. Es viable para `wheel-picker` y `lens-picker`. |
| 6 | **Accesibilidad y limpieza.** Se conservan los controles nativos, el teclado completo y `prefers-reduced-motion`. `destroy()` libera todo. | Teclado completo (`Tab`, flechas, `Enter`/`Espacio`, `Esc`) y anillo de foco solo para teclado. Movimiento reducido con `mk_ui::set_reduced_motion`. En gpui, soltar la entidad libera sus tareas y suscripciones. Lo que hay que vigilar es el coste en reposo: nada se anima si no está activo (0 % de CPU). |

Reglas de `AGENTS.md` que también aplican aquí:

- Reutilizar las primitivas compartidas (`press`, `swatch`, `pop`, blur en listas, `rollDigits`). No se
  inventan curvas ni paletas ajenas.
- Diseñar los estados **inicial, hover, press, foco, selección, disabled, vacío y error**.
- Las demos usan los propios controles del kit (en la galería, `Select` y no un menú del sistema).
- Verificar en claro y oscuro, en la tarjeta de 640 × 460 del playground y en ventana grande.

---

## 2. Sistema de color

### 2.1 Capas

El web tiene **37 roles Material 3** (`--md-sys-color-*`) por paleta y modo. Sobre ellos, `tokens.css`
define una **capa semántica de 23 tokens `--mk-*`** que usan todos los componentes. `mk_theme` tiene
`Colors`, que es un subconjunto de esa capa más los roles propios de escritorio. Ahora tiene además:

- `mk_theme::tokens::palettes::*`, con las 19 paletas completas (37 roles, claro y oscuro) como
  `Palette`/`M3Roles`;
- `MkRoles`, la capa `--mk-*` completa (`MkRoles::from_m3(&roles)` o `theme.mk_roles()`);
- `Theme::from_palette(PaletteId, Mode)`, que construye un `Theme` desde cualquier paleta web.

### 2.2 Correspondencia de roles

Ojo con la numeración: **el web cuenta las superficies desde 1 y `mk_theme` desde 0**. Son las mismas
cinco: `surface_N` de mk = `--mk-surface-(N+1)`.

| Rol M3 | Token web | `Colors` (mk_theme) | `MkRoles` | Uso |
|---|---|---|---|---|
| `background` | `--mk-bg` | `bg` | `bg` | Lienzo de la ventana. |
| `surface` | `--mk-surface` | (= `bg`) | `surface` | Superficie base. |
| `surface-container-lowest` | `--mk-surface-1` | `surface_0` | `surface_1` | Tarjetas sutiles, código, el terminal flotante, inputs en reposo. |
| `surface-container-low` | `--mk-surface-2` | `surface_1` | `surface_2` | Hover suave en filas, nivel 2. |
| `surface-container` | `--mk-surface-3` | `surface_2` | `surface_3` | Controles tonales, pista del slider, píldora inactiva, fondo del segmentado. |
| `surface-container-high` | `--mk-surface-4` | `surface_3` | `surface_4` | Campos de texto (`.mk-field`), chips, hover activo, **píldora activa de escritorio**. |
| `surface-container-highest` | `--mk-surface-5` | `surface_4` | `surface_5` | Máxima elevación, cabeceras de tabla, presionado. |
| `on-surface` | `--mk-text` | `text` | `text` | Texto e iconos activos. |
| `on-surface-variant` | `--mk-muted` | `muted` | `muted` | Etiquetas, metadatos, placeholders. |
| `primary` | `--mk-accent` | `accent` | `accent` | Indicadores activos, foco, cursores, progreso. |
| `on-primary` | `--mk-on-accent` | `on_accent` | `on_accent` | Texto sobre `accent`. |
| `primary-container` | `--mk-accent-soft` | — (derivado) | `accent_soft` | Relleno de `.mk-button` por defecto, chip seleccionado, indicador del segmentado. |
| `on-primary-container` | `--mk-on-accent-soft` | — | `on_accent_soft` | Texto sobre `accent_soft`. |
| `secondary-container` | `--mk-secondary-soft` | — | `secondary_soft` | Botón tonal, badges. |
| `on-secondary-container` | `--mk-on-secondary-soft` | — | `on_secondary_soft` | |
| `outline` | `--mk-outline` | `outline` | `outline` | Bordes de controles enfocados, divisores marcados, borde del switch. |
| `outline-variant` | `--mk-outline-soft` | `outline_soft` | `outline_soft` | Borde de 1 px de las superficies flotantes y divisores suaves. |
| `error` | `--mk-error` | `error` | `error` | Validación y acción destructiva. |
| `on-error` | `--mk-on-error` | — | `on_error` | |
| `error-container` | `--mk-error-soft` | — | `error_soft` | Fondo de un campo inválido o de una alerta. |
| `on-error-container` | `--mk-on-error-soft` | — | `on_error_soft` | |
| `scrim` | `--mk-scrim` | `scrim` (con alfa propio) | `scrim` | Velo de modales. |
| `shadow` | `--mk-shadow-color` | — | `shadow_color` | Sombras. |
| — | `--mk-glass-inverse` (texto al 86 %) | — | `glass_inverse` + `GLASS_INVERSE_ALPHA` | Cristal inverso: popovers, `command-search`, tooltip de gráficas. |

Roles solo de escritorio, sin equivalente web. Los mantiene `mk_theme` y `Theme::from_palette` los hereda
del modo:

| `Colors` | Por qué existe |
|---|---|
| `accent_strong` (+ `_hover`, `_press`, `_gradient_top`, `on_accent_strong`) | El "azul de acción" de Selachi (`#005EEB`): el relleno del único `ActionButton` por vista. En el web es lo más cercano a `.mk-button--primary`, y coincide con el `primary-container` de la paleta `blue` en oscuro (`#005EEB`). Con un acento propio se deriva con contraste ≥ 4,5:1 sobre texto blanco. |
| `success` / `warning` / `info` (+ `on_*`) | El web no tiene roles de éxito ni de aviso (usa `--mk-status-color` puntual y el verde del punto de estado). Una app de escritorio con procesos, git y agentes los necesita. Se garantiza ≥ 4,5:1 sobre `bg..surface_2`. |
| `glass` | Tinte base de las zonas esmeriladas (sidebar, drawers). Ver §6.3. |
| `terminal` (`TerminalColors`) | ANSI de 16 colores para terminal o código. |

### 2.3 Reglas de uso del acento (web → escritorio)

1. **El acento es señal, no decoración.** En el web se usa para el estado activo, la selección, el
   progreso, la confirmación y el foco. En GPUI, igual.
2. **La acción principal.** El web llena `.mk-button` con `accent-soft` y `.mk-button--primary` con
   `accent`. En escritorio (línea Selachi) hay **un único `ActionButton` por vista** con `accent_strong`, y
   el resto de botones son tonales (`surface_2/3`). Se mantiene porque una herramienta densa necesita una
   sola llamada a la acción clara. Para paletas web sin azul, `accent_strong` se deriva del `primary`.
3. **La selección.** En el web, el indicador del segmentado y el chip seleccionado usan `accent-soft`.
   En escritorio la línea vigente es **activo = píldora gris** (`surface_3`). Es una divergencia
   consciente: en una app con muchas zonas, el gris evita que todo compita con el foco. **Propuesta:**
   pestañas, navegación y filas usan la píldora gris. Los segmentados de ajustes, los chips de filtro y
   los radios-tarjeta usan `accent_soft` (de `theme.mk_roles()`), como en el web.
4. **`accent_strong` nunca es texto sobre oscuro.** Hay un test que lo comprueba. Para un enlace o un
   texto acentuado se usa `accent`.

### 2.4 Contraste

El web no publica ratios y pide emparejar cada rol con su `on-`. `mk_theme` los convierte en tests. Las
cifras son WCAG 2.x:

| Par | Mínimo | Dónde se comprueba |
|---|---|---|
| `text` / `bg` | 7:1 | `ui_text_contrast` y `every_palette_meets_the_contrast_floors` (19 paletas × 2 modos) |
| `text` / `surface_4` | 7:1 | paletas |
| `muted` / `bg` y `muted` / `surface_2` | 4,5:1 | ambos |
| `on_accent` / `accent`, `on_error` / `error`, `on_error_soft` / `error_soft` | 4,5:1 | ambos |
| `on_accent_soft` / `accent_soft`, `on_secondary_soft` / `secondary_soft` | 4,5:1 | paletas y `MkRoles::from_theme` |
| `accent` / `bg` (indicador), `error` / `bg`, `outline` / `bg` | 3:1 (elemento de UI) | paletas |
| `on_accent_strong` / `accent_strong` (reposo y press) | 4,5:1; hover 3:1 | `the_action_button_reads_on_every_swatch_and_mode`, `from_palette_maps_the_roles_and_keeps_the_rest` |
| `success`/`warning`/`info` sobre `bg..surface_2` | 4,5:1 (texto); sobre `surface_4`, 3:1 | `semantic_roles_read_as_text_on_every_surface` |
| cursor del terminal / fondo | 3:1 | `ansi_contrast_on_background`, paletas |

**Hallazgos en las paletas web (0.20.4).** Algunas no llegan a esos mínimos. Quedan listadas en
`KNOWN_LOW` (`palette.rs`) para que una regresión nueva falle:

- `orange` claro: `on-primary`/`primary` 2,81. `pastel-pink` claro: 2,25.
- `primary`/`background` < 3 en claro: `new2` (1,88), `orange` (2,68), `pastel-pink` (2,17).
- `pastel-pink` claro: `error`/`background` 1,56 y `outline`/`background` 3,50 (pasa el mínimo de 3, está en
  la lista por prudencia).
- `on-primary-container`/`primary-container` < 4,5: `new` (3,38 en ambos modos), `orange` oscuro (2,81),
  `pastel-pink` oscuro (2,65).
- `on-secondary-container`/`secondary-container`: `new` claro 4,50 (justo) y oscuro 4,24.

Consecuencia para los componentes: con esas paletas, **no se pinta texto en `accent` sobre claro**. Las
acciones rellenas usan `accent_strong` + `on_accent_strong`, que siempre leen.

### 2.5 Paletas y modos

| Web | GPUI |
|---|---|
| 19 paletas (`black, blue, purple, neogreen, green, red, orange, pink, pastel-pink, brown, super-blue, cold-blue, modern-1, gray, oled, funny, new, new2, black-green`). 10 visibles en el selector por defecto. | `PaletteId::ALL` / `tokens::palettes::ALL`, con `slug`, `name`, `seed` y `hidden`. |
| Modo `light` / `dark` / `system` (`data-mk-mode`, `prefers-color-scheme`) | `Mode::Light` / `Mode::Dark` / `Mode::Oled`. Para "sistema", la app lee `window.appearance()` (Selachi ya lo hace en `theme_for`). |
| Paleta por defecto: `neogreen` (`default-theme.css`). La documentación usa `oled`. | Por defecto `Theme::dark()`, la línea Selachi (ver §2.6). `tokens::palettes::DEFAULT` = `Neogreen` queda como dato. |
| `generateTheme(seed, { variant })`: los 37 roles desde un color con HCT de Material | **No portado.** `with_accent` deriva solo el acento y la acción. Portar la generación HCT completa es trabajo aparte (crate `material-colors`), ver el lote 9 del plan. |
| OLED = paleta `oled` (negro puro / blanco puro) | `Theme::oled()` (Selachi) o `Theme::from_palette(PaletteId::Oled, Mode::Dark)` (web exacto). `Mode::Oled` con otra paleta usa sus roles oscuros. |

### 2.6 Diferencias entre los temas por defecto y el web (no se cambian)

El encargo era no cambiar el aspecto de Selachi. `Theme::dark/light` no han cambiado; `Theme::oled()` adopta los
colores web del OLED por decisión del usuario (2026-11-30, ver la fila).
Estas son las diferencias con la paleta web de la que descienden. El test `builtin_themes_vs_web_palettes`
las fija.

| Tema mk | Paleta web más cercana | Coincide | Difiere |
|---|---|---|---|
| `Theme::dark()` | `black` (oscuro) | `bg #131316`, las 5 superficies, `text #E4E2E5`, `muted #C5C6CE`, `outline #8E9098`, `outline_soft #44474E`, `error #FFB4AB` | `accent` `#00AAFF` frente a `#B4C7ED`; `on_accent` `#001E2E` frente a `#1E304F` |
| `Theme::light()` | `black` (claro) | `bg #FBF9FC`, superficies, `text #1B1B1E`, `muted #44474E`, `outline #75777E`, `outline_soft #C5C6CE`, `error #BA1A1A` | `accent` `#00AAFF` frente a `#000000`. El ring de foco cian sobre blanco tiene 2,6:1, así que el anillo usa `accent_strong` `#005EEB` en claro (`Theme::focus_ring`, decisión 2026-11-30, §7). |
| `Theme::oled()` | `oled` (oscuro) | `bg #000`, las 5 superficies (`surface_1 #0C0C0C`), `text #FFFFFF`, `muted #A1A1A1`, `outline #6E6E6E`, `outline_soft #242424`, `error #FFB4AB` (decisión 2026-11-30: colores del web) | `accent #00AAFF` frente a `#FFFFFF`; `on_accent #001E2E` frente a `#000000`. |

La landing de Selachi usa `oled` con `--mk-accent: #00AAFF` en oscuro y `#005EEB` en claro, el mismo
criterio que `Theme::oled()`. Por eso las diferencias de acento son intencionadas. Los textos y contornos
del OLED (antes `E4E2E5`/`C5C6CE`/`8E9098`, de la historia de Selachi) son ya los del web.

---

## 3. Tipografía

| Web | mk_theme |
|---|---|
| `--mk-font`: DM Sans | `fonts::UI_FAMILY = "DM Sans"`, embebida (OFL) |
| `--mk-font-mono`: Geist Mono (código, atajos, cifras tabulares, badges de versión) | `fonts::MONO_FAMILY = "Geist Mono"`, embebida |
| Display editorial: Instrument Serif en cursiva + DM Sans 700 con tracking −0,06 em (portadas) | No aplica a una app (es una portada de marketing). Si una pantalla de bienvenida lo necesita, se embebe Instrument Serif en la app, no en el kit. |
| Iconos: Material Symbols Rounded (fuente variable) | Iconos SVG pixel art de `mk_icons` (§9) |

Escala Material 3 (`tokens::type_scale`, `TypeStyle { size, line_height, weight, tracking }`).
`relative_line_height()` da el valor para `line_height(relative(..))` y `font_weight()` el `FontWeight`:

| Estilo | Web (tamaño / línea / peso / tracking) | Constante | Escala de escritorio actual (`Typography`) |
|---|---|---|---|
| display-large | 57 / 64 / 400 / −0,25 | `DISPLAY_LARGE` | — |
| display-medium | 45 / 52 / 400 / 0 | `DISPLAY_MEDIUM` | — |
| display-small | 36 / 44 / 400 / 0 | `DISPLAY_SMALL` | — |
| headline-large | 32 / 40 / 400 / 0 | `HEADLINE_LARGE` | — |
| headline-medium | 28 / 36 / 400 / 0 | `HEADLINE_MEDIUM` | `ui_size_display` 28 |
| headline-small | 24 / 32 / 400 / 0 | `HEADLINE_SMALL` | — |
| title-large | 22 / 28 / 400 / 0 | `TITLE_LARGE` | (`ui_size_xl` 20, fuera de escala) |
| title-medium | 16 / 24 / 500 / 0,15 | `TITLE_MEDIUM` | — |
| title-small | 14 / 20 / 500 / 0,1 | `TITLE_SMALL` | `ui_size_body` 14 |
| body-large | 16 / 24 / 400 / 0,5 | `BODY_LARGE` | — |
| body-medium | 14 / 20 / 400 / 0,25 | `BODY_MEDIUM` | `ui_size_body` 14 |
| body-small | 12 / 16 / 400 / 0,4 | `BODY_SMALL` | `ui_size_sm` 12 |
| label-large | 14 / 20 / 500 / 0,1 | `LABEL_LARGE` | (botones) |
| label-medium | 12 / 16 / 500 / 0,5 | `LABEL_MEDIUM` | `ui_size_sm` 12 |
| label-small | 11 / 16 / 500 / 0,5 | `LABEL_SMALL` | `ui_size_xs` 11 |

**Densidad de escritorio.** `Typography` tiene además 13 (`ui_size_md`, texto por defecto) y 15
(`ui_size_lg`, títulos de panel), que no están en la escala M3. Se mantienen: una app de escritorio
tiene más densidad que la web (ver §10). **Regla para los componentes portados:** los controles usan
`label-large` (14/500) como el web, y el texto de cuerpo usa `body-medium` (14) o el 13 de escritorio en
listas densas. Tracking: gpui no tiene `letter-spacing`. Con 0–0,5 px a 11–16 px la diferencia no se
nota, así que se ignora (está documentado en `TypeStyle`).

---

## 4. Espaciado y densidad

| Web | mk_theme |
|---|---|
| `--mk-space-1..16`: pasos de 4 px (4, 8, 12, 16, 20, 24, 28, 32, 36, 40, 44, 48, 52, 56, 60, 64) | `Spacing::S1..S16` (todos) y `tokens::space::*` |
| `--mk-breakpoint` 680 px (navegación móvil) | `tokens::space::BREAKPOINT`. En escritorio el equivalente es el ancho de ventana: `mk_ui::WidthClass` / `is_narrow` (la galería pliega la barra por debajo de 960). |

Alturas de control (web → escritorio):

| Control | Web | Escritorio propuesto |
|---|---|---|
| Botón | 40 (`sm` 32 con radio 12, `lg` 48) | 32 por defecto (`sm` del web), 28 compacto en barras y 40 en diálogos. `ActionButton` Md 36 / Lg 40. |
| Campo | 56 de alto, 16 de padding, radio 16 | 32 (radio 12) en formularios densos; 40 o 44 en diálogos. Fondo `surface_3` (= `--mk-surface-4`). |
| Chip | 32, padding 16, cápsula | 24–28, cápsula |
| Segmentado | contenedor con 4 de padding, ítems de 40, cápsula | ítems de 28, contenedor de 36, cápsula |
| Switch | 52 × 32, pulgar 16 → 24 (activo) → 28 (presionado) | 36 × 20 hoy. Propuesta: 40 × 24 con pulgar 12 → 16 → 20 (misma proporción) |
| Checkbox | 18, radio 6 | 18–20, radio 6 |
| Fila de menú | 48 (compacta 36), radio 20 | 28–32, radio 10–12 |

**Densidad.** Una ventana de escritorio con ratón y teclado vive en `sm` (32 px). Los objetivos táctiles
de 40–48 px del web se reservan para diálogos y pantallas de bienvenida.

---

## 5. Radios y bordes

| Token web | Valor | Uso web | mk_theme |
|---|---|---|---|
| `--mk-radius-xs` | 8 | Checkboxes, badges, `kbd` | `Radius::XS` (también `CONTROL` 8) |
| `--mk-radius-sm` | 12 | Botón `sm` de 32, celdas, tooltips compactos | `Radius::SM` |
| `--mk-radius-md` | 16 | Campos, menús, tarjetas | `Radius::MD` |
| `--mk-radius-card` | 1rem = 16 | Tarjetas | `tokens::radius::CARD` |
| `--mk-radius-lg` | 24 | Paneles, bento, contenedores de demo | `Radius::LG` |
| `--mk-radius-xl` / `bubble` | 32 | Burbujas, barras flotantes | `Radius::XL` / `BUBBLE` |
| `--mk-radius-2xl` / `dialog` | 40 | Diálogos (0 a pantalla completa) | `Radius::R2XL` / `DIALOG` |
| `--mk-radius-3xl` / `chat` | 48 | Ventanas de chat | `Radius::R3XL` / `CHAT` |
| `--mk-radius-4xl` / `dock` | 64 | Docks, islas | `Radius::R4XL` / `DOCK` |
| `--mk-radius-full` | 999 | Botones, píldoras, segmentados, chips | `Radius::FULL` |
| — | 10 / 8 / 6 | — | `Radius::PILL` / `CONTROL` / `CHIP`: radios propios de escritorio para controles de 20–28 px |

**Contradicción en el web.** `DESIGN.md` asigna `sm 12` a botones compactos y `md 16` a campos y
tarjetas. La página `/design/` publicada dice "xs 8 botones compactos y chips; sm 12 campos, tarjetas y
código; md 16 superficies y paneles". Y el CSS real (`field.css`) usa 16 en los campos. **En GPUI se sigue
el CSS:** campo 16 (12 en la versión densa de 32 px), tarjeta 16, botón `sm` 12. La contradicción se
apunta para que se corrija en el repo web.

**Radios en escritorio.** Un control de 28 px con radio 999 es una cápsula, que es lo que pide el web. La
`PILL` de 10 que usa mk_ui hoy en botones y pestañas es un rectángulo redondeado, no una cápsula. Ver la
lista de desviaciones (§12).

**Bordes.**

- Web: el borde de 1 px va en `--mk-outline-soft` (tarjetas, tablas, divisores). En foco, el campo dibuja
  un anillo interior de 2 px con el acento. El botón `outlined` usa un anillo interior de 1 px
  (`outline-soft`) y el switch, 2 px de `outline`.
- Escritorio (línea Selachi): **sin líneas divisorias**. Las zonas se separan por tono, y `outline_soft`
  de 1 px queda solo para las superficies flotantes. Es compatible con el web, que también separa por
  tono, solo que más estricto. Las tablas portadas (`data-table`) pueden usar divisores `outline_soft`
  entre filas porque el web los usa ahí.

---

## 6. Elevación, sombras y cristal

### 6.1 Sombras

| Web | Valor | GPUI |
|---|---|---|
| `--mk-shadow` | `0 9 21 / .10, 0 38 38 / .09, 0 85 51 / .05` | `tokens::shadow::SHADOW`: `[(x, y, blur, alfa)]` → `Vec<BoxShadow>` |
| `--mk-shadow-soft` | `0 9 21 / .05, 0 38 38 / .045, 0 85 51 / .025` | `tokens::shadow::SHADOW_SOFT` |

`div().shadow(vec![BoxShadow { .. }])` acepta varias capas. El lote 1 añade el helper
`mk_ui::elevation::{shadow(theme), shadow_soft(theme)}`. En los temas oscuros la sombra apenas se ve, y
en OLED nada. Ahí la elevación la dan el tono (`surface_2`/`3`) y el borde `outline_soft`.

### 6.2 Cristal inverso (popovers, `command-search`, tooltip de gráficas)

- Web: `--mk-glass-inverse` = texto al 86 % + `backdrop-filter: blur(16px)` + bisel especular interior
  (`--mk-glass-bevel`).
- GPUI: no hay `backdrop-filter`. Se pinta el color `text` con alfa 0,86 (`MkRoles::glass_inverse` +
  `GLASS_INVERSE_ALPHA`), un borde interior de 1 px con `bg` al 30 % para simular el bisel y la sombra
  `0 12 32 −12` con `shadow_color` al 40 %. Sin blur no se pierde legibilidad: al 86 % el fondo casi no
  se ve.

### 6.3 Liquid glass (`.mk-glass`, `liquid-glass`, `glass-switch`)

- Web: superficie translúcida con `blur(4–12px)`, aro cónico especular que gira en hover y brillo
  diagonal con `mix-blend-mode: screen`. `liquid-glass` refracta el fondo con un filtro SVG.
- GPUI: **no se traduce literalmente**. Lo que sí hay:
  - **Ventana con acrílico** (`WindowBackgroundAppearance::Blurred` en Windows 11): es el cristal real
    del sistema, y lo usa `colors.glass` en la sidebar y los drawers.
  - **Superficie "cristal" dentro de la ventana:** tinte `glass` con alfa, borde de 1 px con un
    `linear_gradient` de blanco al 30 % a transparente (el aro especular, estático) y una banda de brillo
    con un gradiente que se desliza en hover. Barato y sin blur.
  - Refracción y lente: se saltan (§10).

---

## 7. Estados, foco y accesibilidad

| Estado | Web | GPUI |
|---|---|---|
| Reposo | Superficie tonal (`surface-1..3`) y borde `outline-soft` | Igual (`surface_0..2`) |
| Hover | **Capa de estado Material**: el color del texto al **8 %** sobre el relleno (`::before`). Inmediato. | `hover(\|s\| s.bg(blend(fg, bg, 0.08)))`, sin transición. El lote 1 lo centraliza en `mk_ui::state_layer(fg, bg, State)`. Hoy cada control elige su propio `surface_N`. |
| Foco + press | Capa al **10 %** | Igual (`active(..)` + foco) |
| Press | `scale(.97)` mientras se mantiene + squash `scaleX .95 / scaleY .90` en 100 ms y vuelta en 500 ms con `CLICK` (o el resorte `press` 400/10, 1,346 s) | gpui no tiene `transform` en `div`. Se emula con tamaño animado: el contenedor reserva el tamaño y el hijo se encoge con márgenes (`inset`) → squash anisótropo real. Ver `press_squash` (§8.4). La aproximación de hoy de `ActionButton` (sombra que desaparece y etiqueta que baja 1 px) se sustituye. |
| Foco (teclado) | `outline: 2px solid accent; outline-offset: 2px`. Solo `:focus-visible`; el foco por puntero no bota. | `mk_ui::focus::wire`: anillo de 2 px en `theme.focus_ring()` (`accent_strong` en claro, `accent` `#00AAFF` en oscuro y OLED) a 2 px de distancia, solo con teclado. Los campos usan anillo interior de 2 px, sin offset (`field.css`). |
| Seleccionado | Píldora o marcador `accent`/`accent-soft`; el cambio viaja con `SIGNATURE` en 450 ms | `accent_soft` en todos los componentes (decisión 2026-11-30): `theme.selected_fill()` / `theme.on_selected()`; los componentes lo adoptan en el lote 2. El indicador viaja con `SIGNATURE` (paridad web, 2026-12-03) |
| Deshabilitado | **0,38** en los controles CSS (`button.css`, `switch.css`, `field.css`); `DESIGN.md` dice **0,45**; sin eventos ni animaciones | `opacity(0.38)` (la cifra del CSS, que es lo que se ve), sin `on_click` ni foco. Hoy mk_ui usa 0,4 y 0,5 (en `select`); se unifica con la constante `mk_ui::DISABLED_OPACITY`. |
| Inválido | Campo con `error-container` + texto `on-error-container`, ayuda en `error`; vibración ±5 px en 300 ms (campo) o `shake` ±4 px en 500 ms con `SHAKE` + `ringPulse` | Igual: fondo `error_soft`, ayuda en `error`, `shake` con un desplazamiento horizontal animado (`left(px(..))` en un contenedor relativo). Se dispara solo al pasar a inválido. |
| Cargando | `loading-button` (cambia de ancho, spinner, éxito o error), `skeleton` (pulso o brillo), `async-state` (fundido de 300 ms + altura deslizante) | `Spinner` (ya existe), `Skeleton` (lote 2), `LoadingButton` (lote 3) |
| Vacío | `empty-state` con ilustración animada | `EmptyState` (existe, sin animar) |

**Accesibilidad en escritorio:**

- Teclado: todo control clicable es una parada de `Tab` con anillo solo para teclado (ya está). Flechas en
  segmentados, radios, menús y listas; `Enter`/`Espacio` activan; `Esc` cierra y **devuelve el foco al
  disparador** (regla web del "origen físico").
- Lectores de pantalla: gpui 0.2.2 no expone accesibilidad (UIA en Windows). **No hay equivalente hoy.**
  Se deja apuntado: cuando gpui lo tenga, cada componente declarará su rol. Mientras tanto, los textos
  visibles siempre se pasan por parámetro.
- Contraste: §2.4.
- Movimiento reducido: §8.5.
- Acento de foco en claro: `#00AAFF` sobre `#FBF9FC` da 2,6:1 (< 3:1, el mínimo para un indicador de
  foco). Decidido (2026-11-30): el anillo usa `accent_strong` (`#005EEB`) en `Mode::Light`, como la landing
  (`Theme::focus_ring`).

---

## 8. Microinteracciones y animación

Muchos componentes del kit web existen **por** su microinteracción: `fuse-button`, `hold-confirm`,
`like-button`, `magnetize-button`, `particle-button`, `loading-button`, `glass-switch`,
`morphing-page-dots`, `notification-bell`, `orbit-menu`, `equalizer-slider`, `password-strength`,
`slide-confirm`, `stretch-slider`... Portarlos sin el movimiento no tiene sentido. Este capítulo recoge el
vocabulario de movimiento del kit, cómo se reproduce en GPUI y el diseño de la capa reutilizable de
`mk_ui` que lo hace posible (**lote 1 del plan**, del que dependen los demás).

### 8.1 Curvas (`tokens::ease`, generado)

`ease::ALL` contiene las 29 curvas como `Ease` (`Cubic`, `Linear` o `Ratio`). Cada una tiene `solve(t)`,
que puede pasar de 1, y `easing_clamped()`, que sirve para `Animation::with_easing`.

| Curva | Definición | Uso canónico |
|---|---|---|
| `SIGNATURE` (= `TINT`) | `linear()` de 21 puntos (deceleración fuerte, no un ease-out cualquiera) | Apertura de diálogos y paneles, `rollDigits`, velos, indicadores de scroll |
| `SWATCH` | `cubic-bezier(.38,.49,0,1.5)` | Selección de tema, indicador de la paginación, pulgar de scroll (el `slideIndicator` de pestañas usa `SIGNATURE`) |
| `SWATCH_LIGHT` | `(.11,1,0,1)` | Fondos de tema (3,5–4,5 s) |
| `CLICK` | `(.37,1.42,.37,1)` | Vuelta del squash de `press()` (500 ms) |
| `POP` | `(.1,.8,0,1.1)` | Entrada de superficies flotantes, menús, insignias, "volver arriba" |
| `PLAYFUL` / `NAV_RADIUS` | `(.38,.49,0,2)` | Cambio elástico de radio y padding |
| `NAV_MOVE` | `(.38,.49,0,1.2)` | Movimiento de navegación |
| `FLOW` | `(.25,.1,.25,1)` | Entradas escalonadas de listas |
| `SHEET` | `(.16,1,.3,1)` | Drawers y hojas inferiores |
| `CLOSE` / `FADE_AWAY` | `(.56,.27,0,1)` | Cierre de modales, fundido de salida |
| `BLUR_AWAY` | `(.37,.35,0,1)` | Blur de salida |
| `WIPE` | `(.38,.49,0,1)` | Calendario, barridos de entrada |
| `SLOT` / `SLOT_RESIZE` | `(.34,1.56,.64,1)` / `(.2,0,0,1)` | Letras de `slot-text` |
| `SHAKE` | `(.6,.6,.12,1.26)` | Sacudida de error |
| `GLASS` | `(.25,1,.5,1)` | Brillo y aro del cristal |
| `SIENA` | `(.19,1,.22,1)` | Hamburguesa (1,1 s) |
| `QUINT` | `(.23,1,.32,1)` | Botón con texto que rueda (0,8 s) |
| `ELASTIC`, `ELASTIC_HOVER` | `linear()` | Rebotes CSS |
| `PRESS`, `SUCCESS` | `linear()` muestreados de los resortes 400/10 y 260/18 | Pulsación y éxito en CSS |
| `LAYOUT_REFLOW`, `SORTABLE_LAND` | `springPath(.52)`, `springPath(.62)` (`Ease::Ratio`) | Reordenar listas y rejillas (Flip), aterrizaje de un ítem arrastrado |
| `IN_OUT`, `LIQUID_SIZE` | cúbicas GSAP | Utilidades |

Las cinco curvas que ya usaba mk_ui (`motion::CLICK`, `POP`, `SHEET`, `WIPE`, `SHAKE`) son idénticas a
las web, y un test lo comprueba.

### 8.2 Duraciones, resortes y escalonado

| Web | Valor | mk_theme |
|---|---|---|
| `--mk-dur-fast` | 250 ms (colapsos, cierres rápidos, cambio de icono) | `duration::web::FAST` |
| `--mk-dur` | 450 ms (indicadores, auto-resize, estándar) | `duration::web::BASE` |
| `--mk-dur-slow` | 700 ms (morph de diálogo, hojas, revelados) | `duration::web::SLOW` |
| `--mk-dur-press` / `-success` | 1,346 s / 0,779 s (lo que tardan en asentarse los resortes) | `duration::web::PRESS` / `SUCCESS` |
| Escritorio actual | 120 / 200 / 320 ms | `duration::FAST/BASE/SLOW` (sin cambios) |

**Recomendación de duración.** El hover es instantáneo en ambos. Para las **transiciones de estado** de
un control (indicador, switch, check, cifras) se usan las duraciones web (450 ms con `SWATCH`): el
rebote de `SWATCH` necesita ese tiempo para leerse, y a 200 ms se ve como un salto. Para la **apertura de
superficies** en escritorio (menús, popovers, tooltips), 200–350 ms con `POP` (el web usa
`TIMING.menu = 0,35 s`). Los diálogos van a 450 ms y no a 700: en escritorio se abren y cierran muchas
veces seguidas. Las duraciones de escritorio de 120/200/320 quedan para hover diferido, tooltips y
fundidos.

Resortes (`tokens::spring`, `Spring { stiffness, damping, mass }`, el mismo modelo que Motion/Framer y
`motionSpring` del web): `PRESS 400/10`, `SUCCESS 260/18`, `UNDERLAY 300/30`, `LETTERS 300/10`,
`CURSOR_FOLLOW 800/35`, `CURSOR_APPEAR 500/30`, `BENTO_ENTER 60/15`, `BENTO_REPEL 300/25`,
`DOCK_PILL 380/30`. `Spring::position(segundos)`, `settle_secs()` (≈ `springDuration` del web: un test
comprueba que `PRESS` da 1,346 s y `SUCCESS` 0,779 s, y que la curva coincide punto a punto con
`--mk-ease-press`/`-success`) y `solve(t)` para usarlo como curva.

Escalonado (`TIMING`): menú 0,35 s y 40 ms entre ítems con 100 ms de retraso; paleta 0,1 s y 10 ms;
formulario 0,35 s y 40 ms; contenido 0,6 s y 60 ms; `flow` 0,5 s y 50 ms; burbujas de chat 0,7 s y 60 ms.
En GPUI: `delay_i = i * stagger` y cada ítem anima `t_i = clamp((t − delay_i) / dur)` dentro de **una**
animación del contenedor, no N animaciones.

### 8.3 Vocabulario de primitivas (`src/motion/micro.ts` y compañía) y su traducción

| Primitiva web | Comportamiento exacto | Traducción GPUI |
|---|---|---|
| `press(el)` | `scaleX .95, scaleY .90` en 100 ms (`power2.out`) y vuelta en 500 ms con `CLICK` | **Squash por tamaño:** caja exterior de tamaño fijo y caja interior con `inset` animado `dx = w·(1−sx)/2`, `dy = h·(1−sy)/2`. Texto e icono siguen centrados (no se escalan; a −5 % no se nota). El icono SVG sí se escala con `with_transformation(Transformation::scale(..))`. |
| `blurIn(rise)` | `y −20, blur 16 → 0, opacity 0 → 1`, 500 ms (`power2.out`), 50 ms de escalonado | `top(px(−20·(1−e)))` + `opacity(e)`. **Sin blur**: se compensa con una opacidad que entra con curva cuadrática (`e²`), que se percibe igual de suave. |
| `blurIn(pop)` | `scale .7, blur 32`, 300 ms con `POP` | Escala por tamaño (desde el ancla) + opacidad, con `POP` |
| `blurIn(soft)` | `scale .96, blur 16` | Escala por `inset` + opacidad |
| `blurOut(up/left/down)` | `y −20` / `x −64` / `y 24` + opacidad 0 + blur 16, 500 ms | Igual, sin blur |
| `collapse(el)` | altura, padding y margen a 0 + opacidad + blur, 250 ms (`power2.in`) | Altura animada (`h(px(h0·(1−e)))` con `overflow_hidden`) + opacidad |
| `shake(el, 4)` | `x [0,−4,4,−4,0]` en 500 ms con `SHAKE` | `left(px(..))` por keyframes. Campo: ±5 px en 300 ms. |
| `ringPulse(el)` | contorno interior 0 → 4 → 0 px en 1 s con `accent-soft` | Borde interior animado (`border_N(px(w))` con `accent_soft`) |
| `burst(origin)` | anillo 0,3 → 1,6 + 7 pares de partículas radiales en `accent`, 450 ms (`power3.out`), fuera a los 380 ms | `canvas()` absoluto sobre el origen: el anillo con `PathBuilder` (círculo con trazo) y las partículas con `paint_quad` redondeados. Una animación de 500 ms; al acabar el elemento desaparece. |
| `rollDigits(el, text, dir)` | Compara alineando a la derecha; solo los dígitos que cambian ruedan (`yPercent ±100`, blur 4) con `SIGNATURE` | `RollingText`: cada carácter es una celda con `overflow_hidden`; las celdas que cambian pintan el viejo y el nuevo desplazados `±h·e`. Ancho de cifra fijo (Geist Mono o `font_features` `tnum`). |
| `slideIndicator(pill, target)` | `x, y, width, height` hasta el destino con `SIGNATURE`, 450 ms | Indicador absoluto detrás de los ítems; los rects de los ítems se miden en `prepaint` (`on_children_prepainted` o `canvas` de medida) y se interpola desde **el rect pintado actual** (interrumpible). |
| `stepChange` / `flowIn` / `flowOut` | Entradas escalonadas con desplazamiento, blur y opacidad | `Stagger` (§8.4) |
| `countTo` / `tweenNumber` | Número que cuenta en 0,6 s | `TweenNumber` + formato |
| `morphOpen`/`morphClose` (FLIP) | La superficie crece desde su botón con blur 8 → 0 y vuelve a él al cerrar | Rect interpolado de `origin_bounds` a `final_bounds` (los dos conocidos) con `SIGNATURE` 450 ms; contenido con fundido durante toda la apertura. Cerrar es lo inverso: el contenido se funde con `CLOSE` (`fadeAway`) toda la duración y la superficie con `power3.in` en el tiempo. |
| `sheetOpen` / `slideOpen` / `pushUnderlay` | Hoja con `SHEET`; el fondo retrocede (`underlay`, resorte 300/30) | Drawer con `SHEET`. El fondo hace un "push" bajando opacidad y añadiendo `inset` de unos pocos px. |
| `confetti` | Partículas con física | `canvas()` con N partículas (posición y velocidad por frame, `request_animation_frame` mientras viven) |
| `reflowLayout` (Flip) | Ítems viajan a su nueva posición con `LAYOUT_REFLOW` | Guardar los rects anteriores por clave y animar el delta (`left`/`top` relativos) con `Ease::Ratio(0.52)` |
| `toggleDetails` | Abrir y cerrar `<details>` en 0,32 s | Altura animada + chevron que gira (`Transformation::rotate` en el SVG) en 0,25 s |
| `enterMessages` / `scrollToLatest` | Burbujas que entran escalonadas; scroll suave al último | `Stagger` + `ScrollHandle` animado con `chatScroll` |
| `revealFrom` | Revelado circular desde un punto | Máscara circular: `canvas` con `PathBuilder` circular como recorte, o un círculo que crece con `rounded_full` + `overflow_hidden` |
| `liquidOpen` (modal líquido) | Canales de resorte: tamaño, radio, contenido, color | Varios `Spring` en paralelo sobre ancho, alto, radio y opacidad: viable |
| Efectos CSS (`effects/`: fade, float, loading, success, text, grain, frost) | Animaciones de entrada, flotación, carga, éxito | `fade`/`success`/`loading` sí (opacidad, tamaño, trazo); `float` solo en estados activos (nada en reposo); `grain`/`frost` no (§10) |

Recetas de texto (`slot-text`, `text-roll`, `letters`, `words`, `mask-text`, `font-cycle`,
`weight-hover`, `fit-text`): `slot-text` y `text-roll` son portables (celdas por carácter como
`rollDigits`). `letters`/`words` con escalado por letra también, porque gpui pinta cada letra en su
propio `div`, aunque cuesta. `mask-text` necesita recorte por línea (`overflow_hidden` por línea:
viable). `font-cycle`/`weight-hover` usan ejes variables por letra; DM Sans embebida es estática por
peso, así que **solo se pueden aproximar** con pesos discretos.

### 8.4 Herramientas de GPUI y reglas de coste

Herramientas:

1. **`with_animation(id, Animation::new(dur).with_easing(f), |el, delta| ..)`**: animación declarativa
   de una vez (o `.repeat()`). Es ideal para entradas y transiciones de estado cortas. Limitación: el
   `id` reinicia la animación, así que para que sea interrumpible hay que componer el valor de partida
   (abajo). gpui exige `delta ∈ 0..=1`, por eso las curvas con rebote pasan por `easing_clamped()` y el
   rebote real se aplica después con `solve(t)` sobre la magnitud (escala o posición).
2. **Estado por frame + `window.request_animation_frame()`**: la entidad guarda
   `Tween { from, to, start: Instant, dur, ease }`. En `render` calcula el valor y, si no ha terminado,
   pide otro frame. Es la vía para animaciones **interrumpibles y retargetables** (indicador, switch,
   resortes, arrastre con inercia) y para física (partículas, confeti, inercia del wheel-picker).
3. **`canvas(prepaint, paint)` + `PathBuilder` + `window.paint_path` / `paint_quad`**: geometría
   arbitraria (trazos que se dibujan, anillos, ondas, partículas, gráficas, firma, waveforms).
4. **`svg().with_transformation(Transformation::rotate/scale/translate)`**: rotar o escalar iconos
   (chevron, campana que oscila, spinner).
5. **`linear_gradient`**, **`BoxShadow`** de varias capas, `opacity`, `rounded`, `border_*`: el resto
   del vocabulario visual.

**Reglas de coste** (la biblioteca promete 0 % de CPU en reposo, y el parche de gpui lo cumple):

- **Animar solo mientras algo está activo.** Al acabar, no se pide más frame. Nada de `.repeat()` en
  reposo, salvo indicadores de actividad real (`Spinner`, `StatusGlyph::Working`), y solo mientras están
  montados y visibles. **Excepción "bucle de actividad"**: esqueleto (`Skeleton`, 1 s), progreso
  indeterminado (barra 1,4 s, anillo 1,1 s), latido de `StatusDot` y el icono de `SaveStatus` al guardar
  leen su fase con `motion::loop_phase` / `motion::loop_frame` (una época compartida, así bucles iguales
  van en fase) y piden frame **solo desde su pintado** (o su render) mientras se muestran; bajo
  movimiento reducido pintan el estado fijo y no piden nada.
- **Una animación por contenedor, no una por ítem** (escalonado calculado dentro).
- **Respetar el movimiento reducido** en el punto único (§8.5).
- **Hover inmediato** (sin tween): el web también lo hace (`quickTo` sin retraso de arranque).
- **Nada bloquea el control:** el modelo cambia al instante y los callbacks se disparan al instante, no
  al acabar la animación.

### 8.5 Movimiento reducido

Web: `prefers-reduced-motion: reduce` → `reduced()`. **Nunca desactiva funciones ni callbacks.** Aplica el
estado final al instante, sin desplazamiento ni partículas. Los cambios de color y opacidad pueden quedarse
(por ejemplo, en el botón con texto que rueda solo cambia el color).

GPUI: `mk_ui::reduced_motion()` resuelve, por orden, la anulación de test por hilo, la preferencia de la
app (`set_motion_preference(MotionPreference::{System, Reduce, Full})`; `set_reduced_motion(bool)` es
`Reduce`/`Full`) y, por defecto, el sistema: en Windows `SPI_GETCLIENTAREAANIMATION` ("Mostrar animaciones
en Windows"), leído una vez por `mk_ui::motion::system_prefers_reduced()` y releído con
`refresh_system_motion()`. Todas las primitivas de la capa de
movimiento consultan ese interruptor y, si está activo, devuelven el valor final (`t = 1`). Se pueden
mantener fundidos de opacidad de ≤ 150 ms. Las partículas, el confeti y los rebotes se omiten.

### 8.6 Capa de movimiento de `mk_ui` (diseño, lote 1)

Módulo `mk_ui::motion` (ampliación del actual). Esbozo de la API:

```rust
use mk_theme::motion::{Ease, Spring, ease, spring};

/// Valor animado interrumpible: retarget desde el valor pintado actual.
pub struct Tween<T: Lerp> { /* from, to, start: Instant, dur: Duration, ease: Ease */ }
impl<T: Lerp + Copy> Tween<T> {
    pub fn new(value: T) -> Self;
    pub fn to(&mut self, target: T, dur: Duration, ease: Ease);      // parte de self.value()
    pub fn value(&self) -> T;                                        // con rebote (solve)
    pub fn is_running(&self) -> bool;
    /// Llamar en render: devuelve el valor y pide el siguiente frame solo si sigue en marcha.
    pub fn tick(&self, window: &mut Window) -> T;
}

/// Resorte físico con velocidad (retarget conservando la inercia): indicador, pulgar, dock.
pub struct SpringValue { /* x, v, target, spring: Spring */ }
impl SpringValue {
    pub fn new(x: f32, spring: Spring) -> Self;
    pub fn set_target(&mut self, target: f32);
    pub fn tick(&mut self, window: &mut Window) -> f32;   // integra dt real; para en reposo
}

pub trait Lerp { fn lerp(a: Self, b: Self, t: f32) -> Self; } // f32, Point, Size, Bounds, Hsla, Rgba

/// Escalonado dentro de una animación: progreso del ítem i.
pub fn stagger(t_secs: f32, i: usize, item: Duration, gap: Duration, delay: Duration) -> f32;

/// Primitivas listas para usar (cada una respeta reduced_motion()):
pub fn press_squash(el: AnyElement, pressed_at: Option<Instant>) -> impl IntoElement; // .95/.90, CLICK 500 ms
pub fn shake(el: AnyElement, started: Option<Instant>, amplitude: f32) -> impl IntoElement; // SHAKE 500 ms
pub fn ring_pulse(started: Option<Instant>, color: Hsla) -> impl IntoElement;          // 1 s
pub fn enter(el: AnyElement, kind: Enter, index: usize) -> impl IntoElement;           // rise | pop | soft (+ stagger)
pub fn exit(el: AnyElement, kind: Exit) -> impl IntoElement;                           // up | left | down
pub fn collapse(el: AnyElement, started: Option<Instant>) -> impl IntoElement;

/// Componentes de movimiento reutilizables:
pub struct RollingText;     // rollDigits / slot-text: RollingText::new(id, "1 234", dir)
pub struct SlideIndicator;  // slideIndicator: pinta la píldora detrás de N ítems medidos
pub struct Burst;           // burst(): anillo + 7×2 partículas en canvas, se autodesmonta
pub struct Confetti;        // confetti(): partículas con física
pub struct DrawPath;        // trazo que se dibuja (check, firma, línea de timeline): progreso 0..1 sobre un path
pub fn morph_rect(from: Bounds<Pixels>, to: Bounds<Pixels>, t: f32) -> Bounds<Pixels>; // FLIP de origen físico

/// Capa de estado Material (hover 8 %, foco o press 10 %) y opacidad de deshabilitado.
pub fn state_layer(fg: Rgba, bg: Rgba, state: Interaction) -> Rgba;
pub const DISABLED_OPACITY: f32 = 0.38;
```

Aceptación del lote 1: tests unitarios de `Tween` (retarget a mitad de camino sin salto, termina y deja
de pedir frames), `SpringValue` (converge, conserva la velocidad al retargetear, se detiene bajo un
umbral), `stagger`, `RollingText` (solo ruedan los dígitos que cambian, alineación a la derecha) y
movimiento reducido (todo `t = 1`). Una página de la galería "Movimiento" con cada primitiva y un
contador de frames que demuestre que en reposo es 0.

---

## 9. Iconografía

### 9.1 Web

- **Material Symbols Rounded** (fuente variable; `FILL 0`, `wght 400`, `GRAD 0`, `opsz 24`; `.mk-icon` con
  `--mk-icon-fill` y `--mk-icon-weight`). Los componentes y el playground usan unas 100 ligaduras: las más
  frecuentes son `arrow_forward`, `check`, `home`, `delete`, `volume_up`, `volume_mute`, `tune`, `settings`,
  `palette`, `folder`, `close`, `download`, `content_copy`, `arrow_outward`, `add`, `upload`, `mail`, `link`,
  `expand_more`, `edit_note`, `arrow_upward`, `search`, `schedule`, `play_arrow`, `notifications`,
  `more_vert`, `logout` y `light_mode`/`dark_mode`.
- **`ICON_PATHS`** (`components/icons.ts`, `MkIcon`): 11 iconos de trazo 24 × 24 (`stroke-width 2`,
  extremos redondeados) que los componentes dibujan sin depender de la fuente: `close`, `expand`,
  `shrink`, `check`, `alert`, `info`, `send`, `mic`, `sparkle`, `grip`, `toTop`.
- **Estados animados**: check que se dibuja (`stroke-dashoffset`, en `hold-confirm`, `loading-button`,
  `save-status`, `slide-confirm`, `fuse-button`), campana que oscila (`notification-bell`), corazón que
  rebota con partículas (`like-button`), spinner (`loading-button`, `async-state`), punto de estado con
  halo que late (`.mk-status__dot`, 1,6 s), hamburguesa que se pliega en X (`.mk-burger`, 1,1 s con
  `SIENA`), flecha que avanza 2 px en hover (`.mk-status`), chevron que gira (`details`, `tree-view`) y
  `mic` con nivel (`voice-dots`).

### 9.2 Escritorio (`mk_icons`)

Línea propia, ya decidida: **pixel art de 16 × 16, solo `<rect>`, `shape-rendering="crispEdges"`, relleno
blanco** (se tiñe con `text_color`). 52 iconos de UI y 15 de tipo de archivo. **No se adopta Material
Symbols:** su trazo redondeado de 24 px rompe la rejilla de 1 px. La regla es usar el **concepto y nombre
web** y **redibujar en la rejilla de 16**. La geometría web solo se toma como guía de proporción.

El mapeo completo web → mk_icons, con lo que falta, está en `docs/inventario-componentes.md` §5.

Iconos animados en GPUI (componentes de `mk_ui`, lote 4):

| Estado | Cómo |
|---|---|
| Check que se dibuja | `DrawPath` sobre un trazo de check vectorial (no pixel art: un trazo de 2 px que crece). Cuando termina, se sustituye por `Icon::Check` pixel art (estado final nítido). |
| Campana que oscila | `svg().with_transformation(rotate(θ(t)))` con `θ = 14°·e^(−4t)·sin(6πt)` durante 900 ms |
| Spinner | Ya existe (`Spinner`, dither). Variante de 8 segmentos pixel art que rotan por pasos (sin antialias) |
| Corazón (like) | `Icon::Heart` + `Icon::HeartFilled`; rebote con `PRESS` en tamaño + `Burst` |
| Punto de estado | `StatusDot`: halo con opacidad 0,6 → 0 y tamaño ×2,6 en 1,6 s. **Solo mientras está "en línea" y visible.** Con movimiento reducido no hay halo. |
| Hamburguesa → X | Tres barras como `div` con `rotate` en un `svg` generado, o dos estados pixel art con un fundido cruzado de 150 ms (escritorio: preferible) |
| Chevron | `Transformation::rotate` 0 → 90° en 250 ms (`details`/`tree-view`); ya hay `Rotation` en `mk_icons` |

---

## 10. Qué no se traduce a escritorio y su equivalente

| Web | Por qué no se traduce | Equivalente de escritorio |
|---|---|---|
| `backdrop-filter: blur` (cristal, `frost`) | gpui no tiene filtros de fondo por elemento | Acrílico de ventana (`Blurred`) para zonas grandes; tinte + gradiente especular estático dentro |
| `filter: blur` en entradas y salidas | No hay filtro por elemento | Opacidad con curva cuadrática + desplazamiento (§8.3) |
| `transform: scale/rotate` en contenedores | Sin transformaciones de `div` | Escala por tamaño o `inset`; rotación solo en `svg` o en `canvas` |
| 3D (`perspective`, `rotateX`) en wheel-picker, carrusel curvo, credit-card | Sin 3D | Proyección cilíndrica calculada (posición, escala y opacidad por fila). El giro de la tarjeta 3D se aproxima con escala X `cos θ`. |
| WebGL (`particle-hero`, `liquid-blend`, `matcap`, `shader-grain`, `shader-blur`) | Sin shaders de usuario en gpui | Se saltan (son de portada) |
| Efectos de cursor (`cursor`, `magnetize`, `glow-card` con el puntero) | Un cursor de cristal en escritorio molesta | `glow-card`: brillo radial que sigue al ratón dentro de la tarjeta (sí, con `on_mouse_move` y gradiente). `cursor`: no. |
| Recetas de scroll de página (parallax, depth-grid, frame-zoom, fill-text, stretch-footer, contrast, scroll-dock, film-hero, editorial-reveal) | Una app no es una página que se desplaza | No. Si una vista larga lo necesita, se usa `ScrollHandle` + revelado al entrar. |
| `prefers-color-scheme` | — | `window.appearance()` + `observe_window_appearance` |
| Breakpoint 680 / navegación móvil | — | `WidthClass` por ancho de ventana. El "móvil" de escritorio es la ventana estrecha: barra lateral plegable. |
| Gestos táctiles (deslizar para descartar, pulsación larga) | Ratón y teclado | Arrastre con ratón + atajos (`Supr`, menú contextual). `swipe-actions` → acciones en hover y menú contextual. |
| Custom elements, React, `destroy()` | Otro modelo | Entidades gpui. Soltar la entidad libera tareas y suscripciones. |
| Material Symbols (fuente variable) | Rompe la línea pixel art | `mk_icons` (§9) |
| Instrument Serif (display editorial) | Portada de marketing | Fuera del kit |
| Letter-spacing | gpui no tiene tracking | Se ignora (≤ 0,5 px) |
| Fuente variable por letra (`font-cycle`, `weight-hover`) | DM Sans embebida en pesos fijos | Pesos discretos (400/500/600) |
| `<dialog>`, `<select>` nativos | gpui no tiene controles nativos | Componentes propios con el mismo teclado |
| Lectores de pantalla (ARIA) | gpui 0.2.2 sin UIA | Pendiente; textos siempre por parámetro |

---

## 11. Generador de tokens

`scripts/gen-themes.mjs` (Node ≥ 18, sin dependencias) lee el repo web y escribe
`crates/mk_theme/src/tokens.rs`:

```powershell
node scripts/gen-themes.mjs                       # busca ../../motion-kit o $env:MK_WEB_KIT
node scripts/gen-themes.mjs --web C:\ruta\motion-kit
node scripts/gen-themes.mjs --check               # sale con 1 si tokens.rs no está al día
```

Qué extrae y dónde queda:

| Fuente web | Rust generado |
|---|---|
| `tokens.css` `--mk-space-*`, `--mk-breakpoint` | `tokens::space::{S1..S16, BREAKPOINT}` |
| `tokens.css` `--mk-radius-*` (resuelve `var()` y `rem`) | `tokens::radius::{CARD, XS, SM, MD, LG, XL, R2XL, R3XL, R4XL, FULL, BUBBLE, DIALOG, CHAT, DOCK}` |
| `tokens.css` `--md-sys-typescale-*` | `tokens::type_scale::{DISPLAY_LARGE..LABEL_SMALL, ALL}` |
| `tokens.css` `--mk-ease-*` (`cubic-bezier`, `linear()` con las posiciones resueltas según CSS Easing 2, alias `var()`) | `tokens::ease::*` |
| `core/gsap.ts` `CURVES` (cúbicas y `springPath` sin variable CSS) | `tokens::ease::{FADE_AWAY, LAYOUT_REFLOW, SORTABLE_LAND, SLOT_RESIZE, LIQUID_SIZE, IN_OUT, SHAKE}` |
| `tokens.css` `--mk-dur*` | `tokens::duration::*` (`= motion::duration::web`) |
| `core/timing.ts` `TIMING.springs` | `tokens::spring::*` |
| `tokens.css` `--mk-shadow*` | `tokens::shadow::{SHADOW, SHADOW_SOFT}` |
| `themes/*.css` + `theme/presets.ts` (+ `default-theme.css` para saber la de por defecto) | `tokens::palettes::{BLACK..BLACK_GREEN, ALL, DEFAULT}`, `PaletteId`, `M3Roles` |

El script falla con un mensaje claro si algo cambia de forma: una paleta sin bloque oscuro, un número
distinto de 37 roles, un preset sin CSS, una curva no reconocida o una `default-theme.css` que no
coincide con ninguna paleta. Formatea la salida con `rustfmt` para que `cargo fmt --check` pase. Con
`--check` sirve para detectar que el web cambió. No se añade a la CI de este repo porque la CI no tiene
el repo web; se ejecuta a mano al subir la versión del kit web.

---

## 12. Desviaciones actuales de mk_ui frente al web (lista de arreglos)

Esto **no se ha tocado** en esta fase. Es la entrada de los lotes del plan (`docs/plan-de-port.md`).

| # | Componente mk_ui | Hoy | Web | Arreglo propuesto |
|---|---|---|---|---|
| 1 | `Button` / `GhostButton` / `IconButton` | radio `PILL` 10, alto 28/32 | cápsula (`FULL`), 40 (`sm` 32 con radio 12) | Cápsula por defecto; `ButtonSize::{Sm 28, Md 32, Lg 40}`; `sm` con radio 12 como en el web |
| 2 | Pulsación (todos) | `ActionButton`: hundido (sin sombra, etiqueta −1 px); `Button`: `opacity 0.88` | squash `.95/.90` + `CLICK` 500 ms, y capa de estado al 10 % | `press_squash` (lote 1) + `state_layer` |
| 3 | Hover (todos) | cambio a `surface_N` elegido a mano | capa de estado: texto al 8 % | `state_layer(fg, bg, Hover)` |
| 4 | Deshabilitado | 0,4 (0,5 en las filas de `Select`) | 0,38 (CSS) / 0,45 (`DESIGN.md`) | `DISABLED_OPACITY = 0.38` en todos |
| 5 | `Pill` (pestaña) y `SegmentedControl` | 28 de alto, radio 10/9, contenedor radio 12 con padding 3, sin indicador que se desliza | contenedor cápsula `surface_3` con padding 4, ítems de 40 en cápsula, indicador `accent_soft` que viaja con `SWATCH` 450 ms | Cápsula + `SlideIndicator`; color del indicador según §2.3 |
| 6 | `Toggle` | 36 × 20, pulgar 14, sin animación | 52 × 32, borde de 2 px `outline`, pulgar 16 → 24 → 28 (press), `SIGNATURE` 300 ms | 40 × 24 con pulgar 12 → 16 → 20, `Tween` del pulgar y del color |
| 7 | `Checkbox` | 20, radio 6, relleno `accent_strong` | 18, radio 6, borde de 2 px `outline`, check en `on_accent` que entra con `scale 0 → 1` y `SIGNATURE` 200 ms | 18; check que se dibuja (`DrawPath`) o escala 0 → 1; relleno `accent` |
| 8 | `TextField` / `TextArea` | 32 de alto, radio `PILL` 10/12 | `surface_4` (= mk `surface_3`), radio 16, anillo interior de 2 px `accent` en foco; inválido con `error_soft` + vibración ±5 px en 300 ms; etiqueta `label-medium` y ayuda `body-small` | Radio 12 (denso) o 16; anillo interior; estado `invalid` con `shake`; `Field` con etiqueta y ayuda (lote 2) |
| 9 | `Select` (disparador y lista) | disparador de 32 con radio 10; filas con radio 8 | abre el `menu` del kit: entrada `POP` con escalonado 40 ms, filas de 48/36 con radio 20, hover al 8 %, foco con anillo interior de 2 px | Menú con `enter(pop)` + escalonado; filas de 32 con radio 12 |
| 10 | `Popover` | radio 12, `BASE` 200 ms con `POP`/`SHEET` | crece desde su botón (morph de origen), radio 16–24, padding 16 | `morph_rect` desde el disparador, 300–350 ms con `POP`; radio `MD` |
| 11 | `Tooltip` | radio 8, sin flecha, sin animación | radio 8, padding 6×10, sombra `0 8 24 −10`, flecha 12×6, aparece con fundido y posición automática | Flecha + sombra + `enter(soft)` 150 ms |
| 12 | `Slider` | pista de 4, pulgar de 14, sin burbuja | pista de 8 con relleno `accent`, pulgar 24 `surface_1` con sombra y punto central, fila de 44, burbuja en `glass_inverse`; el pulgar se desliza (0.5 s `SWATCH`; 0.14 s `power3.out` al arrastrar) y la tecla lo empuja (1.18 → 1) | Igual que el web (lote 3, 2026-12-04); burbuja sin escala .9 (GPUI) |
| 13 | Duraciones | `FAST/BASE/SLOW` 120/200/320 | 250/450/700 | Transiciones de estado con `duration::web::BASE`; superficies a 300–350 ms (§8.2) |
| 14 | Sombras | ad hoc | `--mk-shadow` (3 capas) | `elevation::shadow(theme)` |
| 15 | `EmptyState` | estático | ilustración animada + acciones | `enter(rise)` escalonado + icono que flota (solo al montarse) |
| 16 | `Spinner` / `StatusGlyph` | dither pixel art | spinner circular | Se mantiene el dither (línea pixel art); se añade `StatusDot` con halo |
| 17 | Selección activa | píldora gris `surface_3` | `accent_soft` | §2.3: decidir (gris para navegación y `accent_soft` para segmentados y chips) |
| 18 | Anillo de foco en claro | `#00AAFF` (2,6:1 sobre `#FBF9FC`) | acento de la paleta (en la landing `#005EEB`) | Decidir: `accent_strong` en `Mode::Light` |
| 19 | Escala tipográfica | 11/12/13/14/15/20/28 | M3 (11/12/14/16/22/24/28...) | Componentes nuevos con `type_scale`; 13/15 solo en listas densas y títulos de panel |
