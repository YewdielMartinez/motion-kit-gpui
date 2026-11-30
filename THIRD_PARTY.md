# Licencias de terceros

| Componente | Ruta | Licencia |
|---|---|---|
| gpui 0.2.2 (con parche) | `vendor/gpui` | Apache-2.0, (c) Zed Industries. Texto en `vendor/gpui/LICENSE-APACHE`. Los cambios están descritos en `vendor/gpui/GPUI_PATCH.md` y en `patches/gpui-motion-kit.patch`. |
| DM Sans | `crates/mk_theme/assets/fonts/DMSans-*.ttf` | SIL OFL 1.1, (c) The DM Sans Project Authors. Texto en `OFL-DMSans.txt`. |
| Geist Mono | `crates/mk_theme/assets/fonts/GeistMono-*.ttf` | SIL OFL 1.1, (c) The Geist Project Authors. Texto en `OFL-GeistMono.txt`. |
| gpui-kit (`positioner.rs`, `toast.rs`) | `crates/mk_ui/src/positioner.rs`, `crates/mk_ui/src/toast_manager.rs` | Apache-2.0, (c) 2024 - 2026 Longbridge (`longbridge/gpui-kit @88530860`). Adaptado a gpui 0.2.2 (`Corner` en lugar de `Anchor`, sin `Role`/`aria_*`) y al ciclo de vida puro de `mk_ui`. |

Los textos de las licencias OFL deben acompañar cualquier redistribución de las fuentes (también dentro de un
ejecutable que las embeba: el crate `mk_theme` las incluye con `include_bytes!`).
