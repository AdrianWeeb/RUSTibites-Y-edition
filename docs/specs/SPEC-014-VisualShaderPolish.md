# SPEC-014 — VisualShaderPolish

- **Estado:** en curso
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

### Decisiones (resueltas al redactar; el usuario pidió proceder)
1. **Desensamblado DXBC:** no hay DXBC ni volcado en el repo (`Here/`, `tools/assets/`). Sin herramienta de desensamblado, el shader se aproxima y cada aproximación se anota en `DEVIATIONS.md` (D1 se mantiene).
2. **Tolerancia de goldens:** sin capturas del juego en el repo, el golden compara la salida propia con una referencia guardada a `t` fijo y tolerancia por canal de **0** (reproducible bit a bit). La tolerancia frente al juego no es requisito de cierre (`AGENTS.md`).
3. **Prioridad:** el exportador de sprites (funcional) va primero: etapa 2, hecha.

## 3. Pruebas
Headless en `crates/bibites-view/src/host/tests.rs` y `crates/bibites-view/src/render/tests.rs`:
1. Golden por efecto a `t` fijo (sinapsis, zona de radio, láser, partículas de Red Death, parallax con cámara fija).
2. Árbol de linaje alejado: posición del ajuste sin el desfase de 0,5 px.
3. Exportador: ruta de guardado y ratio de píxel de salida respetados (dimensiones del PNG y ruta escrita).

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Auditoría: DXBC disponible, globals del parallax en `BackgroundManager`, capturas de referencia | sin commit (ver registro) |
| 2 | Exportador de sprites: `SpriteGeneratorSavePath` y Output Pixel Ratio (test 3) | hecha, ver registro |
| 3 | Árbol de linaje 0,5 px (test 2) | pendiente: causa no identificada, ver registro |
| 4 | Parallax del fondo experimental (test 1) | pendiente |
| 5 | Sinapsis, zona de radio, láser, partículas de Red Death (test 1) | pendiente |

## 5. Criterio de cierre
- [ ] Tests sintéticos de la sección 3 en verde
- [ ] `scripts\check.ps1` exit 0
- [ ] Invariantes de `AGENTS.md` auditadas
- [ ] `docs/PARITY_REMAINING.md` y `docs/CHANGELOG.md` actualizados
- [ ] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
- **Etapa 1 (auditoría):** no hay DXBC en el repo ni capturas del juego; `Here/` solo trae C#. `BackgroundManager.cs` no fija globals de cámara para el parallax (solo `_SimSize`, `_ShadeFadeDistance`, `_ShadeStart`, `_ShadeEnd`), así que los valores de cámara del puerto son estimados, como dice la spec. El tablero citaba `SpriteExporter.cs`; la fuente real es `SpriteGenerator.cs`.
- **Etapa 2 (exportador):** `SpriteGeneratorSavePath` y `ImageRatio` se guardan en el JSON de ajustes (`app/user_settings.rs`, claves `SpriteGeneratorSavePath` e `ImageRatio`, rango 1..50, por defecto 10). `editor_save_sprite` escribe en la carpeta recordada si existe, si no en la carpeta de datos, y la recuerda tras guardar (`SpriteGeneratorSavePath.SetValue`). Sin diálogo del sistema: el puerto no lo tiene (ya estaba anotado). Pruebas: `the_saved_png_is_the_sheet_magnified_by_the_output_pixel_ratio` (requiere assets del juego; sin ellos se omite) y `the_sprite_ratio_and_save_folder_persist_and_clamp`. Hash del commit: pendiente.
- **Etapa 3 (linaje):** la fórmula de ajuste a la altura del juego (`LineageTreePanel.PlaceTree` y `LineageWindow.ZoomToScale`) coincide con `lineage_tree.rs::place` y `lineage_view.rs::zoom_to`, línea a línea. No se encontró de dónde sale el desfase de 0,5 px: falta una captura del juego con el árbol alejado. Etapa abierta.
- **Etapas 4 y 5:** no empezadas. Sin DXBC ni capturas, los parámetros de cámara y los shaders se estiman; antes de portarlos hay que decidir si se acepta la aproximación (D1) con su entrada en `DEVIATIONS.md`.
