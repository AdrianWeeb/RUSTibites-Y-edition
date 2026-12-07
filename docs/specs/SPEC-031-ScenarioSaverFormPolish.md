# SPEC-031 — ScenarioSaverFormPolish

- **Estado:** cerrada
- **Rama:** `fix/spec-031-scenario-saver-form`
- **Ítem:** — (reporte del usuario en diálogo Save Scenario del Scenario Editor)

## 1. Objetivo y alcance
Corregir tres defectos visuales en el formulario de guardado de escenarios (`emit_saver_form`, compartido por el editor de escenarios del menú y el `ScenarioSaver` en el mundo):

1. **Ajuste de línea (`wordWrap`) en `Scenario Description`:**
   - En `crates/bibites-view/src/ui/ui_runtime/compose.rs:1809-1815`, `wrap_words` solo se aplica a una lista cerrada de rutas y no incluye `/DescriptionItem/Description/` (el texto del campo `Scenario Description` en `UI/ScenarioEditor/Saver`). Como resultado, las descripciones largas se desbordan por la derecha del recuadro blanco y cruzan por encima de la vista previa.
2. **Ocultar `ResetToPreview` cuando `form.refresh` es `None`:**
   - En `crates/bibites-view/src/ui/ui_runtime/mod.rs:2143`, `set_active(&mut root, true)` activa todos los descendientes de `Saver`, incluido `ResetToPreview`. Cuando `form.refresh` es `None` (editor de escenarios del menú), el botón nunca se desactiva y asoma detrás de la esquina superior izquierda de la vista previa.
3. **Alineación exacta de `Scenario Preview Image` dentro de su marco con `UIScale != 1.0`:**
   - En `crates/bibites-view/src/ui/ui_runtime/mod.rs:2333-2342`, la textura `UiDraw::Pixels` se posiciona con `(preview_x + 10.0 + dx, content_top + 38.1 + dy)` mientras el marco `/Preview Section/preview` se dibuja a través de `replay_replacement`. Con `UIScale = 0.75`, la imagen queda desplazada respecto al borde del marco.

**Fuera de alcance:** scroll vertical de descripciones que superen la altura del cuadro; habilitar `Upload new image` (sigue fuera de alcance según SPEC-016 D2).

## 2. Contratos
- **D1 (word-wrap en descripción):** `compose.rs` habilita `wrap_words` cuando `text.word_wrap` es `true` para el texto de `/DescriptionItem/Description/` (respetando los márgenes TMP del campo y su ancho útil en píxeles de pantalla), de modo que ningún glifo rebase el borde derecho del recuadro de descripción.
- **D2 (`ResetToPreview`):** si `form.refresh.is_none()`, `set_active(node, false)` oculta `ResetToPreview`; si `form.refresh.is_some()`, se mantiene activo y en su rectángulo dentro del marco.
- **D3 (alineación del preview):** el rectángulo de `UiDraw::Pixels` de la vista previa se deriva del mismo rectángulo efectivo que `replay_replacement` calcula para `/Preview Section/preview` (con inset de 10 unidades de referencia por lado), garantizando alineación exacta en cualquier relación de aspecto y `UIScale` (`0.5`, `0.75`, `1.0`, `1.25`).

## 3. Pruebas
- **Test sintético 1 (word-wrap):** construir el frame de `emit_save_form` con una descripción de 200+ caracteres en una sola línea (sin `\n`) y verificar que todas las llamadas de texto emitidas dentro de `Description` tienen ancho `<=` ancho del recuadro y generan múltiples líneas.
- **Test sintético 2 (`ResetToPreview`):** verificar que con `form.refresh == None` no se emite ningún draw ni texto perteneciente a `ResetToPreview`, y que con `form.refresh == Some(..)` sí aparece.
- **Test sintético 3 (alineación del preview con `UIScale = 0.75`):** construir el frame de `emit_save_form` a `1920x1080` con `UIScale = 0.75` y `1.0` y verificar que el `UiDraw::Pixels` de la vista previa queda estrictamente centrado dentro del `NineSlice`/rectángulo de `/Preview Section/preview` con margen `10 * scale` por los cuatro lados (`±1 px`).

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Habilitar word-wrap en `Scenario Description`, ocultar `ResetToPreview` cuando `refresh == None` y alinear `UiDraw::Pixels` al marco `/Preview Section/preview` + tests sintéticos | `9409cb7` |

## 5. Criterio de cierre
- [x] Tests sintéticos de la sección 3 en verde
- [x] `scripts\check.ps1` exit 0
- [x] Invariantes de `AGENTS.md` auditadas
- [x] `docs/CHANGELOG.md` actualizado
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
- Etapa 1 (`9409cb7`): (1) `compose.rs` habilita `wrap_words` con `slack = 0.0` en `/DescriptionItem/Description/Text Area/Text`; (2) `emit_saver_form` (`ui_runtime/mod.rs`) oculta `ResetToPreview` cuando `form.refresh.is_none()` y corrige `set_rect` con `x1 = x0 + w, y1 = y0 + h` cuando está activo; (3) `UiDraw::Pixels` de la vista previa deriva su posición y tamaño del `NineSlice` efectivo de `/Preview Section/preview` emitido por `replay_replacement` (inset `10 * scale`), manteniéndolo centrado a cualquier `UIScale` y relación de aspecto. Tests sintéticos `saver_form_wraps_long_description_within_box`, `saver_form_hides_reset_to_preview_when_refresh_is_none` y `saver_form_aligns_preview_pixels_inside_frame_at_ui_scales`.
- Gate `scripts\check.ps1`: exit 0 (`fmt`, `clippy -D warnings`, 1002 tests en `bibites-view` y todo el workspace en verde).
- Auditoría de invariantes: solo UI en `bibites-view/src/ui/ui_runtime/`, sin archivos planos nuevos, simulación Faithful intacta.
