# AGENTS.md — guía para agentes que trabajan en motion-kit-gpui

Léelo entero antes de tocar nada. Es el punto de entrada; los detalles están en `docs/`.

## Qué es

Librería de UI para apps de escritorio en **Rust + GPUI** que reproduce la línea de diseño del
**motion-kit web** del usuario (`@yewdiel21/motion-kit`, playground: https://motion-kit-playground.vercel.app,
código fuente local: `C:\Users\venta\Desktop\motion-kit`). La consume **Selachi**
(`C:\Users\venta\Desktop\Terminal`) y debe servir para cualquier otra app de escritorio del usuario.

Repo público: https://github.com/YewdielMartinez/motion-kit-gpui (rama `main`). Licencia MIT
(código propio); `vendor/gpui` es Apache-2.0; las fuentes son OFL (ver `THIRD_PARTY.md`).

## Mapa del repo

| Ruta | Qué hay |
|---|---|
| `crates/mk_theme` | Tokens: `Theme` (claro / oscuro / OLED, `with_accent`, `focus_ring()`, `selected_fill()`), `tokens.rs` **generado** (19 paletas × claro/oscuro, roles M3 + `--mk-*`, espaciado, radios, tipografía, 29 curvas, 9 resortes, sombras), `motion` (curvas y resortes), fuentes DM Sans y Geist Mono embebidas |
| `crates/mk_icons` | Iconos pixel-art 16×16 (`Icon`, `FileIcon`) + test de reglas SVG |
| `crates/mk_ui` | Componentes + **capa de movimiento** (`mk_ui::motion`) + `testing` (feature `test-support`) + auditoría de layout |
| `crates/mk_panels` | Contrato de paneles y pestañas (`PanelProvider`, `PanelRegistry`, `PanelZone`, `TabModel`…) |
| `examples/gallery` | **mk-gallery**: storybook (Fundamentos, Movimiento, Iconos, 22 componentes, Paneles) |
| `vendor/gpui` | gpui 0.2.2 parcheado (vsync bajo demanda, texturas perezosas, medida de texto correcta). Ver `vendor/gpui/GPUI_PATCH.md` y `patches/gpui-motion-kit.patch` |
| `scripts/gen-themes.mjs` | Generador de `mk_theme/src/tokens.rs` desde el CSS del motion-kit web |
| `scripts/shot.ps1` | Captura de ventana con PrintWindow (sin enviar entrada) |
| `docs/teoria-de-diseno.md` | **Teoría de diseño**: web → GPUI, token por token, y §8 microinteracciones |
| `docs/inventario-componentes.md` | Las 186 piezas del motion-kit web clasificadas A (portar) / B (adaptar) / C (no aplica) |
| `docs/plan-de-port.md` | **Plan por lotes**, reglas de trabajo en paralelo, criterios de aceptación, decisiones del usuario |
| `docs/referencia-gpui-kit.md` | Qué lógica de longbridge/gpui-kit conviene adaptar (con atribución) |

## Comandos

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run -p mk-gallery -- --page button --theme dark      # flags: --page --theme --lang --accent --size WxH --open
cargo build --release -p mk-gallery                         # target\release\mk-gallery.exe (dist\ está ignorado)
node scripts/gen-themes.mjs                                 # regenera tokens.rs desde ..\..\motion-kit
node scripts/gen-themes.mjs --check                         # falla si tokens.rs está desactualizado
powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts\shot.ps1 -Exe target\release\mk-gallery.exe -Out shots\x.png -ExeArgs "--page,colores,--theme,dark"
```

`shots/` está en `.gitignore`. Capturas que se publican: `docs/screenshots/`.

## Estado (2026-12-04)

- Lotes 2–9 hechos (ver `docs/proximos-lotes.md`, sección Estado). Siguiente: lote 10 de `docs/proximos-lotes.md`.

### Histórico (2026-11-30)

- ✅ Extracción desde Selachi (`theme`, `ui_kit`, `panel_api`, iconos, gpui parcheado).
- ✅ Fase 0: teoría, tokens generados, inventario, plan.
- ✅ **Lote 1, capa de movimiento**: `Tween`, `SpringValue`, `Stagger`, capas de estado, elevación,
  movimiento reducido (sigue a Windows), presión, sacudida, anillo, entrada/salida, plegado,
  `RollingText`/`TweenNumber`/`NumberFormat`, `SlideIndicator`, `Morph`, `Burst`, `DrawPath`, `Confetti`.
  Integrado en `a766c33`; demos vivas en la página Movimiento de la galería.
- ⏳ **Lote 2 (siguiente)**: arreglos de los controles base (lista de desviaciones de
  `inventario-componentes.md`) aplicando las decisiones del usuario, más estas piezas de gpui-kit
  (propuestas, pendientes de confirmar con el usuario): posicionador de popups con volteo y recorte
  (`positioner.rs`), deshacer/rehacer en `TextField`/`TextArea` (`undo_history.rs`), `ToastManager`.
- ⏳ Lotes 3–11: ver `docs/plan-de-port.md`.
- ⏳ El repo remoto: el usuario sube con `git push -u origin main` (a los agentes se les deniega el push).

## Decisiones del usuario (vinculantes)

1. Selección activa = `accent_soft` (`Theme::selected_fill()`), como en web, en todos los componentes.
2. Anillo de foco = `#005EEB` (`accent_strong`) en claro, `#00AAFF` en oscuro y OLED (`Theme::focus_ring()`).
3. Duraciones de estado de controles = escala web 250 / 450 / 700 ms (`mk_ui::motion::duration`).
   Los retardos de tooltip y fundidos cortos usan `mk_theme::motion::duration` (120/200/320).
4. OLED con los colores del web (texto `#FFFFFF`).
5. Iconos en **dos estilos**: trazo web (SVG de `icons.ts` + Material Symbols) y pixel-art 16×16.
   `mk_icons` debe ofrecer ambos (p. ej. `IconSet::Stroke` / `IconSet::Pixel`).
6. Tipografía DM Sans en la UI; Geist Mono **solo** para código.
7. Todo lo que es "puramente animación" pero útil en escritorio se porta (no se descarta por ser animación).

## Reglas para agentes

- **Trabajo en paralelo**: cada agente es dueño de sus archivos (reglas en `docs/plan-de-port.md`).
  Archivos compartidos (`lib.rs`, registro de la galería, `icon.rs`) solo los toca el integrador del lote.
  Nunca `cargo fmt --all` si hay otros agentes: usa `cargo fmt -p <crate>`.
- **Movimiento** (detalle en `crates/mk_ui/src/motion/mod.rs`, sección "Extension points"):
  el tiempo sale de `motion::now()`; los frames se piden solo con `request_frame`, `Tween::tick` o
  `SpringValue::tick`; un efecto que arranca por un evento guarda `Option<Instant>`; **cero frames en
  reposo** (`motion::testing::assert_idle`); movimiento reducido = estado final al instante.
- **Componentes**: todos los estados (reposo, hover, foco de teclado, pulsado, deshabilitado 0.38,
  error, cargando), su microinteracción característica, teclado completo, página en la galería
  (`examples/gallery/src/pages/components/<nombre>.rs` + una línea en `pages/registry.rs` + snippets en
  `snippets/<nombre>.rs`), tests y capturas en claro/oscuro/OLED que **mires** antes de entregar.
- **Texto y layout**: ningún texto en columna de letras, nada fuera de su contenedor; etiquetas cortas
  (números, unidades, chips) `whitespace_nowrap`; textos largos con elipsis o salto por palabras;
  hay sondas en `mk_ui::layout_probe` / `layout_audit` para tests.
- **Iconos**: SVG 16×16, `viewBox="0 0 16 16"`, `fill="#fff"`, `shape-rendering="crispEdges"`, solo `<rect>`
  en coordenadas enteras (el test `svg_rules` lo comprueba). El set de trazo seguirá sus propias reglas.
- **Tokens**: nunca edites `tokens.rs` a mano; cambia el CSS web o el generador y regenera.
- **gpui**: no actualices gpui sin rehacer el parche (`GPUI_PATCH.md`). Si portas código de gpui-kit,
  adapta a gpui 0.2.2 (`Anchor`→`Corner`, sin `Role`/`aria_*`), añade cabecera
  `// Adapted from longbridge/gpui-kit <ruta> @88530860, Apache-2.0` y una fila en `THIRD_PARTY.md`.
- **Prohibido**: entrada sintética a ventanas (SendKeys, mover el ratón), commits con datos privados,
  push (lo hace el usuario), `git reset/stash/checkout` sobre trabajo ajeno. Una denegación de
  permiso es definitiva.
- **Commits: NUNCA.** Los agentes no hacen commits (ni locales) ni push en este repo: el usuario hace
  todos los commits él mismo para que no aparezca ningún asistente como coautor. Deja los cambios sin
  commitear (sin `git add` tampoco) y en tu informe lista los archivos tocados y propón un mensaje de
  commit en español para que el usuario lo use si quiere.
- **Verificación antes de entregar**: fmt, clippy `-D warnings`, tests, capturas mirada; informa con
  los códigos de salida reales y lo que **no** verificaste.

## Cómo lo usa una app

```toml
[dependencies]
mk_theme  = { git = "https://github.com/YewdielMartinez/motion-kit-gpui" }
mk_ui     = { git = "https://github.com/YewdielMartinez/motion-kit-gpui" }
mk_icons  = { git = "https://github.com/YewdielMartinez/motion-kit-gpui" }
mk_panels = { git = "https://github.com/YewdielMartinez/motion-kit-gpui" }
[patch.crates-io]
gpui = { git = "https://github.com/YewdielMartinez/motion-kit-gpui" }
```

Para desarrollar contra una copia local, `.cargo/config.toml` (ignorado) con
`[patch."https://github.com/YewdielMartinez/motion-kit-gpui"]` apuntando a las rutas locales
(ejemplo en Selachi: `.cargo/config.toml.example`). No hagas commit de un `Cargo.lock` resuelto con el
override activo.
