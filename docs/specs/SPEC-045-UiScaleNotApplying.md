# SPEC-045 — UiScaleNotApplying

- **Estado:** cerrada
- **Rama:** `fix/spec-045-ui-scale`
- **Ítem:** — (reporte del usuario: el ajuste «UI Scale» no cambia nada en pantalla)

## 1. Objetivo y alcance
Que cambiar «UI Scale» (Smaller 0.5 … Larger 1.25) en Settings reescale la interfaz al instante, en el menú y en la partida, sin reiniciar.

Referencia: `Here/` `UIScaler.totalScale` (`CanvasScaler.scaleFactor` = `ScreenResolutionFactor * UIScale`); el visor ya lo calcula en `UiFrame::scaler` (`ui/mod.rs`) a partir de `ui_scale_settings()`.

**Fuera de alcance:** «Screen Resolution» y «Automatically Detect Screen Resolution» (misma tubería; se comprueban en el test, no se rediseñan). Nuevos tamaños o valores del ajuste.

## 2. Auditoría (lectura de código, sin medir)
- `apply_user_settings` (`host/mod.rs:747`) llama a `ui::set_ui_scale_settings` y se invoca tras cada clic del menú, arrastre de slider y selector de color (`host/window.rs` ~1473, 1555, 1581). El ajuste llega al valor global; el problema está aguas abajo.
- **Causa probable 1.** `ui_frame_cache_key` (`host/window.rs:352`) decide si se reusa el HUD del mundo con `width`, `height`, cursor, texto, velocidad, flags y semilla. **No incluye la escala de interfaz.** Con el HUD en reposo (la condición `idle_world_hud`), cambiar la escala deja la clave igual y se devuelve el cuadro anterior. SPEC-043 corrigió dos cachés del mismo tipo (`ui_runtime/mod.rs` ~1419 y ~1533, que ya mezclan `scale`); esta quedó fuera.
- **Por verificar en la etapa 1:** que el menú de título y el panel de ajustes dentro de la partida (overlay a tamaño de ventana de creación) se redibujan con la escala nueva (`overlay_dirty`), y que ningún otro estado cacheado por tamaño (paneles, posiciones fijadas, cámara/`ortho`) se queda con la escala vieja. Si aparece otra causa, se arregla aquí con su test.

## 3. Contratos
- **D1:** toda caché o clave que dependa del tamaño de ventana también depende de `ui_scale_settings()` (los tres valores).
- **D2:** el cambio de escala toma efecto en el cuadro siguiente al clic de la opción, en menú y en partida.
- **D3:** con escala 1.0 (y los demás valores por defecto) el resultado es idéntico al de hoy bit a bit (la clave no cambia el dibujo, solo cuándo se reusa).

## 4. Pruebas (sintéticas, sin `testdata/`)
- **T1:** HUD en reposo: construir con escala 1.0, cambiar `set_ui_scale_settings(true, 1.0, 0.5)` y pedir de nuevo; el cuadro devuelto es nuevo y sus rectángulos cambian de tamaño en proporción (falla hoy).
- **T2:** lo mismo con «Screen Resolution» manual y con «Automatically Detect» activado y desactivado.
- **T3:** flujo completo: elegir una opción del desplegable «UI Scale» en el estado del menú, `apply_user_settings`, y comprobar `ui_scale_settings()` y el cuadro del HUD.
- **T4:** escala 1.0 conserva el cuadro actual (D3).

## 5. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | T1–T4 en rojo; escala en la clave del HUD; comprobación de las demás cachés por tamaño; arreglo de lo que T3 revele | `e7669bd` |
| 2 | Cierre: `scripts\check.ps1`, hashes, `CHANGELOG.md`, índice | cierre (este commit) |

## 6. Criterio de cierre
- [x] Tests T1–T4 en verde
- [x] `scripts\check.ps1` exit 0
- [x] Invariantes de `AGENTS.md` auditadas
- [x] `docs/CHANGELOG.md` actualizado
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 7. Registro
- **Etapa 1:** causa confirmada: `ui_frame_cache_key` no incluía la escala; T1, T2 y T3 fallaban antes del arreglo (T4 pasaba). Arreglo: `UiFrameCacheKey.scale` = `ui_scale_settings()` (los tres valores). Tests en `host/ui_scale_tests.rs` (T1–T4; los que construyen el HUD temático se omiten sin fuentes locales, como los demás de `host/tests.rs`).
- Auditoría de las demás cachés por tamaño: menú de título y panel de ajustes en partida no cachean cuadro (`build_menu_texture` reconstruye con `UiFrame::scaler` cuando `overlay_dirty`, que cada clic activa); `ui_runtime/mod.rs` ~1419 y ~1533 ya mezclan `scale`. T3 no reveló otra causa. `cargo test -p bibites-view` y clippy en verde.
- **Etapa 2:** `scripts\check.ps1` exit 0. Invariantes auditadas (solo `host/`, archivo de tests nuevo pequeño). Hash de la etapa 1: `e7669bd`.
