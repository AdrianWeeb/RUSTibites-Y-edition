# SPEC-016 — ScenarioSaverPreview

- **Estado:** cerrada
- **Rama:** `fix/spec-016-scenario-saver-preview`
- **Ítem:** — (fallo de UI propio, sin referencia de paridad)

## 1. Objetivo y alcance
Al guardar un escenario desde el formulario del mundo (`ScenarioSaver`, botón Save de los ajustes), la vista previa muestra siempre «No Preview Image Could Be Found» aunque el mundo esté a la vista. El escenario se guarda sin imagen (`img.png` ausente o vacío) y los botones de la vista previa no hacen nada.

**Auditoría (código actual):**
- `open_scenario_saver` (`crates/bibites-view/src/editors/scenario_saver.rs:133-176`) toma la foto una sola vez, con `world_screenshot()`, en el momento de abrir. Si devuelve `None`, `picture` y `picture_png` quedan vacíos y el formulario dibuja el placeholder (`ui_runtime/mod.rs:2272-2280`).
- `world_screenshot()` (`panels/save_panel.rs:611-615`) devuelve `None` si `world_away()` es verdadero, es decir, si el mundo está en el hilo de simulación (`app/sim_editors.rs:143`). El formulario fuerza `paused = true` pero no trae el mundo de vuelta antes de capturar; `ensure_world_home` solo corre en `settle_world`, después del input.
  **Confirmado:** sonda temporal en `app/simulation_thread_tests.rs` (ya revertida). Con el mundo en el hilo (`world_away=true`) al pulsar Save: `picture=false`, `paused=true`. Tras `ensure_world_home()`: `picture=true`. La causa es el mundo fuera de casa al capturar.
- Los botones de la vista previa (refrescar, subir/descargar) no tienen acción: `SaverForm` solo expone `ACTION_NAME`, `ACTION_DESCRIPTION`, `ACTION_SAVE` y `ACTION_CLOSE`, y no existe ningún handler de `ResetToPreview` ni de la subida de imagen fuera de `data/tooltip_data.rs`.
- El aviso «ya existe» sí funciona (`exists` en `ui_runtime/mod.rs:2100`).

**Fuera de alcance:** cambiar el formato de `img.png`, la resolución (`PICTURE = 400`), y la subida de imagen propia del jugador (se decide en D2).

## 2. Contratos
- **D1:** la captura se hace con el mundo en casa. `open_scenario_saver` llama a `ensure_world_home()` antes de `world_screenshot()`. Motivo: `world_screenshot` necesita el mundo entero y el pausa no lo devuelve.
- **D2:** los botones de la vista previa que no tienen acción se resuelven así: «refrescar» (`ResetToPreview`) recaptura el mundo con una nueva `UiAction`; «subir/descargar» se oculta mientras no exista su flujo. Pendiente de confirmar por el usuario.
- **D3:** si la captura falla, el formulario muestra el placeholder como hasta ahora y el guardado sigue permitido, pero `last_action` lo indica. Nunca se bloquea el guardado por la imagen.
- Invariante: la captura es determinista (mismo estado del mundo, mismo PNG). No cambia la simulación ni el estado de `paused` más allá de lo que ya hace el formulario.

## 3. Pruebas
Tests sintéticos (sin `testdata/`), en `crates/bibites-view/src/editors/scenario_saver.rs`:
- **Antes del fix (debe fallar):** mundo en hilo de simulación (`world_away = true`) → al abrir el formulario, `picture` es `None`.
- **Después del fix:** el mismo caso deja `picture` y `picture_png` con datos (PNG con cabecera `89 50 4E 47`).
- Guardado completo: escenario guardado con `img.png` no vacío y `ScenarioData` legible.
- Refrescar (D2): una acción de refresco recaptura y reemplaza `picture`.
- Placeholder: con `picture` a `None`, el nodo `noPreview` queda activo; con imagen, inactivo.

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Test rojo que reproduce `picture == None` con el mundo en hilo y el refresco sin acción | — (rojo verificado, sin commit propio) |
| 2 | D1: traer el mundo a casa antes de capturar (`take_saver_picture`) | commit de etapas 2-3 |
| 3 | D2: acción de refresco (`ACTION_REFRESH`, `ResetToPreview`), ocultar «Upload new image»; D3: aviso en `last_action` si no hay imagen | commit de etapas 2-3 |
| 4 | Verificación visual opcional en local (no requisito de cierre) | no hecha |

## 5. Criterio de cierre
- [x] Tests sintéticos de la sección 3 en verde (`the_saver_takes_the_picture_with_the_world_on_the_thread`, `the_refresh_recaptures_the_picture_of_the_world`, y los existentes de `scenario_saver`)
- [x] `scripts\check.ps1` exit 0
- [x] Invariantes de `AGENTS.md` auditadas (cambios solo en `editors/scenario_saver.rs`, `ui/ui_runtime/mod.rs` y `app/simulation_thread_tests.rs`)
- [x] `docs/PARITY_REMAINING.md` no aplica; `docs/CHANGELOG.md` actualizado
- [x] Estado `cerrada` en esta spec y en `docs/specs/README.md` (el foco lo rota el usuario: no se tocó la línea de foco, que tiene cambios ajenos sin commitear)

## 6. Registro
Auditoría inicial y confirmación de la causa: sección 1. Tests de sección 3 rojos antes del cambio y verdes después. Verificación visual de la posición del botón refrescar: pendiente (etapa 4, opcional); la caja del botón es una aproximación de la esquina de la vista previa.
Hashes de commit: se registran tras el commit de cierre.
