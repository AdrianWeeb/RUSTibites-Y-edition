# SPEC-014 — VisualShaderPolish

- **Estado:** borrador
- **Rama:** `feat/spec-014-visual-shader-polish`
- **Ítem:** UI-P1-3 de `docs/PARITY_REMAINING.md`

## 1. Objetivo y alcance
Pulido visual: globals de cámara del parallax del fondo experimental (hoy estimados), animación del shader de sinapsis, shader animado de zona de radio, láser de muerte, partículas de feromona roja de Red Death, desfase de 0,5 px del árbol de linaje al ajustar alejado, y ajustes `SpriteGeneratorSavePath` / Output Pixel Ratio del exportador de sprites.
Referencia: shaders sin decompilar (DXBC), `OneUseScripts/BackgroundManager.cs`, `UIReferences/LineagePanel/LineageTreePanel.cs`, `ManagementScripts/{SpriteGenerator,SpriteGeneratorInitializer}.cs`, `SettingScripts/SpriteGeneratorSettings.cs`, `SettingHandles/SpriteGeneratorSettingsManager.cs` (el tablero cita `SpriteExporter.cs`, que no existe). Rust: `crates/bibites-view/src/render/` (`internals_shaders/`, `phero_particles.rs`, `sprite_export.rs`), `crates/bibites-view/src/lineage/lineage_tree.rs`.
**Fuera de alcance:** simulación de Red Death (SPEC-010).

## 2. Contratos
- **D1:** los shaders se portan desde el DXBC desensamblado cuando sea posible; donde no, se aproxima y se anota en `DEVIATIONS.md` con la captura de referencia.
- **D2:** goldens PNG headless con tolerancia por píxel fijada en la spec al cerrar cada etapa (no se relaja después).
- **D3:** solo render; fingerprint intacto.

### Decisiones abiertas
1. **Desensamblado DXBC:** ¿se dispone de herramienta/volcado (p. ej. de `tools/assets/`), o el objetivo es aproximación visual validada con capturas?
2. **Tolerancia de goldens:** ¿exacto, o ΔE/diferencia por canal máxima (valor)? Las animaciones dependen del tiempo: ¿se fija `t` en los tests?
3. **Prioridad:** ¿los ajustes del exportador de sprites (funcionales) van antes que el pulido puramente visual?

## 3. Pruebas
Headless en `crates/bibites-view/src/host/tests.rs` y `crates/bibites-view/src/render/tests.rs`:
1. Golden por efecto a `t` fijo (sinapsis, zona de radio, láser, partículas de Red Death, parallax con cámara fija).
2. Árbol de linaje alejado: posición del ajuste sin el desfase de 0,5 px.
3. Exportador: ruta de guardado y ratio de píxel de salida respetados (dimensiones del PNG y ruta escrita).

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Auditoría: DXBC disponible, globals del parallax en `BackgroundManager`, capturas de referencia | — |
| 2 | Exportador de sprites: `SpriteGeneratorSavePath` y Output Pixel Ratio (test 3) | — |
| 3 | Árbol de linaje 0,5 px (test 2) | — |
| 4 | Parallax del fondo experimental (test 1) | — |
| 5 | Sinapsis, zona de radio, láser, partículas de Red Death (test 1) | — |

## 5. Criterio de cierre
- [ ] Tests sintéticos de la sección 3 en verde
- [ ] `scripts\check.ps1` exit 0
- [ ] Invariantes de `AGENTS.md` auditadas
- [ ] `docs/PARITY_REMAINING.md` y `docs/CHANGELOG.md` actualizados
- [ ] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
Hashes de etapa y notas de auditoría.
