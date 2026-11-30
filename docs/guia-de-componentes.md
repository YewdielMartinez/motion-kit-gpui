# Guía para crear o portar un componente

Receta paso a paso para añadir un componente a `mk_ui` siguiendo la línea del motion-kit web.
Léela junto con [teoria-de-diseno.md](teoria-de-diseno.md) (qué valores usar) y
[plan-de-port.md](plan-de-port.md) (qué toca en cada lote y quién edita cada archivo).

## 0. Antes de escribir código

1. Busca el componente en [inventario-componentes.md](inventario-componentes.md): clase (A/B/C),
   boceto de API, qué componente actual sustituye o amplía, tamaño y prioridad.
2. Mira el original web en `C:\Users\venta\Desktop\motion-kit\packages\motion-kit\src\components\<nombre>`
   (estructura, estados, animación característica) y en el playground
   (https://motion-kit-playground.vercel.app). Se porta el **comportamiento y la línea de diseño**,
   no el DOM ni el CSS literal.
3. Si la lógica existe en gpui-kit, revisa [referencia-gpui-kit.md](referencia-gpui-kit.md) antes de
   reinventarla (y respeta su atribución Apache-2.0).

## 1. Forma del componente

Dos patrones, según tenga o no estado propio:

| Patrón | Cuándo | Ejemplos actuales |
|---|---|---|
| **`RenderOnce` sin estado** (`#[derive(IntoElement)] struct X {...}`) | El valor lo guarda quien lo usa y vuelve a pintar desde un callback (`on_change`, `on_click`). | `Button`, `Pill`, `Toggle`, `SegmentedControl`, `Checkbox` |
| **Entidad con estado** (`Entity<X>` + `impl Render`, emite eventos con `EventEmitter`) | Tiene estado interno no trivial (texto, cursor, apertura, scroll, selección). | `TextField`, `Select`, `SelectionGroup` |

Convenciones de la API (copia las de `controls.rs` y `button.rs`):

- Constructor `X::new(id, &theme, ...)`. El `id` (`impl Into<SharedString>`) identifica el elemento
  y su foco; el `Theme` se copia (`*theme`, es `Copy`).
- Constructores por variante cuando la web tiene variantes (`Button::primary/tonal/ghost`).
- Builders encadenables que consumen `self`: `.selected(i)`, `.disabled(true)`, `.icon(Icon::X)`,
  `.tooltip("…")`, `.focusable(false)`, `.on_change(...)`.
- Callbacks como `Rc<dyn Fn(valor, &mut Window, &mut App)>`.
- Ningún texto visible por defecto (la app pasa sus cadenas; la librería no fija idioma).
- Documentación con ejemplo en cada `pub` (los ejemplos con ventana pueden ir `ignore` / `no_run`).

## 2. Diseño: de dónde salen los valores

Nunca escribas colores ni medidas sueltas: todo sale de `mk_theme`.

| Necesitas | Úsalo así |
|---|---|
| Colores | `theme.colors.*` (superficies `surface_0..4`, `text`, `muted`, `outline`, `accent`, `accent_strong`, `error`…) y `theme.mk_roles()` para los roles `--mk-*` del web |
| Selección activa | `theme.selected_fill()` / `theme.on_selected()` (= `accent_soft`, decisión del usuario) |
| Foco de teclado | `theme.focus_ring()` (`#005EEB` en claro, acento en oscuro/OLED) con anillo de 2 px a 2 px |
| Hover / pulsado / deshabilitado | `mk_ui::state_layer(fg, bg, Interaction::Hover/Press/Focus)` (8 % / 10 %) y `DISABLED_OPACITY` (0.38) |
| Espaciado y radios | `Spacing::*` y `Radius::*` (cápsulas = `Radius::FULL`) |
| Tipografía | `theme.typography` (DM Sans; Geist Mono solo para código) y los estilos M3 de `mk_theme::tokens::type_scale` (`BODY_MEDIUM`, `LABEL_LARGE`…) |
| Sombras | `mk_ui::elevation::shadow(theme)` / `shadow_soft(theme)` |
| Curvas, resortes y duraciones | `mk_ui::motion::{ease, spring, duration}` (escala web 250/450/700 ms para estados de control) |

Prueba siempre en los tres temas (`Theme::light()`, `dark()`, `oled()`) y con un acento distinto
(`theme.with_accent(...)`): ningún color debe estar "quemado" para un tema.

## 3. Interacción y accesibilidad

- **Foco**: usa `mk_ui::focus` (`focus::handle`, `focus::wire`, `ring_element`). El anillo aparece solo
  con navegación por teclado (`input_modality()`); `debug_force_focus_ring(&[ids])` lo fuerza para
  capturas.
- **Teclado**: Tab / Shift+Tab entre controles (acciones `FocusNext` / `FocusPrev`); Enter y Espacio
  activan; flechas dentro de grupos (radio, segmentado, listas); Escape cierra overlays (`PopoverCancel`).
- **Ratón**: el cursor de mano en lo pulsable; lo deshabilitado no reacciona ni recibe foco.
- **Overlays**: abren desde su disparador (`Morph`) y deben voltear/recortarse en el borde de la
  ventana (posicionador pendiente del lote 2; hasta entonces, `Placement` de `Popover`).

## 4. Movimiento (microinteracción característica)

Usa la capa `mk_ui::motion`; las reglas completas están en `crates/mk_ui/src/motion/mod.rs`
(sección "Extension points"). Resumen:

1. El tiempo sale de `motion::now()`; nunca de `Instant::now()` directamente (los tests congelan el reloj).
2. Los frames se piden solo con `motion::request_frame(window)`, `Tween::tick` o `SpringValue::tick`.
3. Un efecto disparado por un evento guarda `Option<Instant>` (p. ej. `pressed_at`) y calcula su
   progreso con `motion::progress(start, dur, now)` + `ease.solve(t)`.
4. Valores que se pueden interrumpir: `Tween<T>` (cualquier `T: Lerp`: f32, píxeles, puntos, tamaños,
   `Bounds`, colores) o `SpringValue`. Redirigir a mitad de camino no salta.
5. Primitivas listas para usar: `press_squash`, `shake`, `ring_pulse`, `enter`/`exit` (+ `Stagger`),
   `collapse`, `RollingText`, `TweenNumber`, `SlideIndicator` (resaltado de selección), `Morph`
   (crecer desde el disparador), `Burst`, `DrawPath` (check que se dibuja), `Confetti`.
6. **Cero frames en reposo.** Un componente quieto no pide frames.
7. **Movimiento reducido** (`motion::reduced_motion()`, sigue a Windows): todo va al estado final al
   instante y no se piden frames; la función del componente no cambia.
8. GPUI no tiene `transform`, `filter` ni `backdrop-filter`: escala = caja interior con inset
   (`press_squash` recibe el tamaño), blur = opacidad, rotación de texto no disponible. Documenta la
   diferencia con el web en el propio componente.

## 5. Archivos que tocas

| Qué | Dónde | Quién |
|---|---|---|
| Componente | `crates/mk_ui/src/<nombre>.rs` (o carpeta si es grande) | tú |
| Export | una línea `pub mod` + `pub use` en `crates/mk_ui/src/lib.rs` | integrador del lote |
| Página de galería | `examples/gallery/src/pages/components/<nombre>.rs` con `pub fn render(g, p, window, cx) -> AnyElement` | tú |
| Registro | `pub mod <nombre>;` en `pages/components/mod.rs` + una `PageDef::new(id, Components, same("Nombre"), components::<nombre>::render).snippets(&[...])` en `pages/registry.rs` | integrador |
| Snippets | `examples/gallery/src/snippets/<nombre>.rs` con bloques `// [clave]` … `// [/]` dentro de funciones que compilan; nombre en `snippet_modules!` de `snippets/mod.rs` | tú + integrador |
| Iconos nuevos | `crates/mk_icons/assets/icons/*.svg` + variante en `Icon` | integrador |

La página de galería muestra: descripción corta (ES/EN con `p.tr(es, en)`), **cada variante y cada
estado** en vivo (`p.row`, `p.cell`), la microinteracción, y snippets que copian la API real.
Estado propio de la página: `g.state::<MiEstado>()` (no amplíes el `Demo` común).

## 6. Tests

- Comportamiento (valor que cambia, eventos, teclado) con `gpui::TestAppContext` y `mk_ui::testing`
  (feature `test-support`): `open_window`, `click_id`, `press`, `type_text`, `bounds_of`.
- Movimiento: `motion::testing::{freeze_clock, advance, FrameProbe, settle, assert_idle,
  reduced_motion_override}`. Comprueba que corre, que termina, **0 frames en reposo** y movimiento reducido.
- Layout: `layout_probe` / `layout_audit` (sin texto en columna, nada fuera de su caja).
- Nada de entrada sintética al sistema: todo se simula dentro de la ventana de test.

## 7. Capturas y entrega

```powershell
cargo build --release -p mk-gallery
powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts\shot.ps1 `
  -Exe target\release\mk-gallery.exe -Out shots\<nombre>-dark.png -ExeArgs "--page,<id>,--theme,dark"
```

Haz claro, oscuro y OLED, **míralas** y corrige antes de entregar. Compara con el componente en el
playground web y anota en el informe lo que difiere a propósito.

Entrega: `cargo fmt -p mk_ui -p mk-gallery`, `cargo clippy --workspace --all-targets -- -D warnings`,
`cargo test --workspace`, **sin commit ni push** (los commits los hace el usuario; deja los cambios sin
commitear y propón un mensaje), e informe con la lista de archivos, los códigos de salida reales y lo
que **no** verificaste.

## 8. Lista de control

- [ ] API como el resto (`new(id, &theme, …)`, builders, callbacks, sin textos por defecto)
- [ ] Valores solo de `mk_theme`; probado en claro, oscuro, OLED y con otro acento
- [ ] Todos los estados: reposo, hover, foco de teclado, pulsado, deshabilitado, error, cargando
- [ ] Teclado completo y foco visible solo con teclado
- [ ] Microinteracción del web portada (o diferencia documentada)
- [ ] 0 frames en reposo y movimiento reducido correcto (con tests)
- [ ] Sin texto en columna ni desbordes (con tests o auditoría)
- [ ] Página de galería con variantes, estados y snippets
- [ ] Capturas en los tres temas revisadas
- [ ] fmt, clippy y tests en verde
- [ ] Sin commit: cambios sin commitear y mensaje de commit propuesto en el informe
