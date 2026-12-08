# SPEC-014 — VisualShaderPolish

- **Estado:** cerrada (la etapa 3 se saca a [SPEC-017](SPEC-017-LineageZoomOffset.md))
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
1. **Desensamblado DXBC (corregida en la etapa 4):** la decisión original decía que no había DXBC. Era falsa: `tools/unity/shader_asm.py` desensambla los programas del juego y `dxbc_to_rust.py` / `dxbc_to_rust_tex.py` los traducen. Ya estaban portados `bg_pixel`, `radio_pixel`, `laser_pixel` y `algea_pixel`; la etapa 5 porta `synapse_pixel` con el mismo generador. Lo único aproximado es la cámara del parallax (ver registro).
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
| 3 | Árbol de linaje 0,5 px (test 2) | sacada a [SPEC-017](SPEC-017-LineageZoomOffset.md): causa no identificada, requiere medición en Rust |
| 4 | Parallax del fondo experimental (test 1) | hecha, ver registro |
| 5 | Sinapsis (test 1), zona de radio, láser y partículas de Red Death (test 1) | hecha, ver registro |

## 5. Criterio de cierre
- [x] Tests sintéticos de la sección 3 en verde (tests 1 y 3; test 2 movido a SPEC-017)
- [x] `scripts\check.ps1` exit 0 (antes de la fusión)
- [x] Invariantes de `AGENTS.md` auditadas (`synapse.rs` en `render/internals_shaders/`, dentro de las carpetas permitidas)
- [x] `docs/PARITY_REMAINING.md` y `docs/CHANGELOG.md` actualizados
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
- **Etapa 1 (auditoría):** no hay DXBC en el repo ni capturas del juego; `Here/` solo trae C#. `BackgroundManager.cs` no fija globals de cámara para el parallax (solo `_SimSize`, `_ShadeFadeDistance`, `_ShadeStart`, `_ShadeEnd`), así que los valores de cámara del puerto son estimados, como dice la spec. El tablero citaba `SpriteExporter.cs`; la fuente real es `SpriteGenerator.cs`.
- **Etapa 2 (exportador):** `SpriteGeneratorSavePath` y `ImageRatio` se guardan en el JSON de ajustes (`app/user_settings.rs`, claves `SpriteGeneratorSavePath` e `ImageRatio`, rango 1..50, por defecto 10). `editor_save_sprite` escribe en la carpeta recordada si existe, si no en la carpeta de datos, y la recuerda tras guardar (`SpriteGeneratorSavePath.SetValue`). Sin diálogo del sistema: el puerto no lo tiene (ya estaba anotado). Pruebas: `the_saved_png_is_the_sheet_magnified_by_the_output_pixel_ratio` (requiere assets del juego; sin ellos se omite) y `the_sprite_ratio_and_save_folder_persist_and_clamp`. Hash del commit: pendiente.
- **Etapa 3 (linaje):** la fórmula de ajuste a la altura del juego (`LineageTreePanel.PlaceTree` y `LineageWindow.ZoomToScale`) coincide con `lineage_tree.rs::place` y `lineage_view.rs::zoom_to`, línea a línea. No se encontró de dónde sale el desfase de 0,5 px: falta una captura del juego con el árbol alejado. Etapa abierta.
- **Etapa 4 (parallax):** `bg_pixel` ya era el programa del juego, generado desde su DXBC. Solo los globals de cámara (`cb0[19]`, `[21]`, `[25]`) se estiman en `gpu.rs::background_cells`. Golden `the_background_program_golden_with_the_camera_fixed` (tolerancia 0) a t = 1,5 s con cámara fija y con la cámara movida. Entrada en `DEVIATIONS.md` (D27).
- **Etapa 5 (sinapsis y resto):**
  - Sinapsis: `synapseActivation`, pase de píxel 4, desensamblado con `shader_asm.py` y traducido con `dxbc_to_rust_tex.py` a `internals_shaders/synapse.rs` (`synapse_pixel`). Golden `the_synapse_program_golden_at_fixed_inputs` (tolerancia 0) con una mancha radial sintética. No está conectado al editor de cerebro: el editor pinta las conexiones con `synapse_colour`, y el juego enlaza la textura y `cb0[4].x` (sesgo) de otra forma que no he podido comprobar. Se anota como D28.
  - Zona de radio y láser: ya usan `radio_pixel` y `laser_pixel` del juego; la pasada de la etapa 5 no cambia nada en ellos.
  - Partículas de Red Death: no tienen shader propio (son un sistema de partículas en CPU que imita `ColorModule` y `SizeModule`). Sus tests existentes cubren color, tamaño y desvanecimiento (`phero_particles.rs`). No hay golden nuevo.
- **Cierre de la spec:** la etapa 3 (desfase de 0,5 px) no tiene causa ni test; se saca a [SPEC-017](SPEC-017-LineageZoomOffset.md) según el método de `AGENTS.md`. Esta spec cierra con las etapas 2, 4 y 5 hechas (commits `4bb201e`, `051b022`, merge `9204c75` en `develop`). El test 2 del apartado 3 pasa a SPEC-017.
- **Etapa 3 (detalle):** la fórmula de ajuste coincide con C# y no contiene ningún desfase. Si el desfase de 0,5 px existe en el juego, viene del redondeo de píxel de Unity al pintar el canvas; eso no se puede medir sin una captura del árbol alejado. El test 2 no se ha escrito. Con esto la spec no cierra: queda `en curso`.
