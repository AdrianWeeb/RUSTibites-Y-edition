# SPEC-025 — GrabWeldLaunchAndEditorPreview

- **Estado:** cerrada
- **Rama:** `fix/spec-025-grab-weld-launch` (desde `develop`)
- **Ítem:** — (reporte del usuario: previews de escenarios, lanzamientos y agarres)

## 1. Objetivo y alcance
Tres fallos independientes.

**A. Bibites que salen volando.** La matriz 3×3 de la soldadura de agarre (`physics/solver.rs`: `solve_weld`, `solve_weld_position` y la caché de `solve_island`) se calcula en `f32`. Con un pellet diminuto agarrado a distancia (masa inversa ~280, inercia inversa ~12.000, brazo ~17) la cancelación deja el determinante con hasta un 377 % de error, y el grupo entero sale al tope de 400 u/s.
Medido sobre dos autosaves del usuario (6.000 ticks, saltos de más de 150 u/s en un tick): 23 y 28 con `f32`; 0 y 0 calculando la matriz en `f64`.

**B. Empujón de mordisco sobre lo agarrado.** `BibiteMouth.MaybeAttack` no empuja si la presa está agarrada por quien muerde (`CheckIfTargetIsGrabbed`, con `desireToGrab > 0`) ni si su salud ya es `<= 0`. `body/mouth.rs` empuja en ambos casos.

**C. Escenarios del editor del menú sin imagen propia.** `write_editor_bundle` (`ui/menu/editor.rs`) conserva el `img.png` del escenario base y el formulario muestra «No Preview» (`emit_save_form`: `picture: None`). El juego captura el panel de vista previa de zonas (`ScenariosEditor.RequestSaveScenario` → `RectScreenShooter.CaptureObject(zonesEditorPanel.previewRT)`).

**Comprobado, sin cambio:**
- Pellets diminutos: el save activa el deterioro de plantas (`decayRate` 0,005) y `MatterDecayProcessor` los encoge hasta desaparecer.
- Agarres entre bibites: en torno al 0,5 % de las bibites sostiene a otra y un 7 % sostiene algo; el código de agarre no cambió con SPEC-004 (solo tests).

**Fuera de alcance:** que lo agarrado no colisione con quien lo sostiene (desviación conocida de `PARITY_REMAINING.md`; explica ver una bibite metida en un pellet que sostiene); el guardado desde dentro del mundo (SPEC-016).

## 2. Contratos
- **D1:** la matriz de la soldadura y su inversa se calculan en `f64` y se devuelven en `f32`, igual en las tres rutas y en serie o multihilo. Es una desviación de la aritmética de Box2D: no está comprobado si el juego produce los mismos lanzamientos.
- **D2:** B reproduce las dos condiciones del C#.
- **D3:** C dibuja la vista previa de zonas del editor a PNG; sin imagen, el guardado sigue permitido.
- El fingerprint dorado puede cambiar si el escenario sintético tiene agarres; se anota.

## 3. Pruebas
- A: soldadura sintética de un cuerpo diminuto a brazo largo con error angular; antes sale disparada, después la velocidad queda acotada. Determinismo 1 vs 4 hilos.
- B: morder una presa agarrada o ya sin salud no cambia su velocidad.
- C: guardar desde el editor tras mover una zona produce un `img.png` distinto del base.

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Soldadura en `f64` (A) | `78e99be` |
| 2 | Empujón de mordisco (B) | `2c46ed7` |
| 3 | Imagen del editor de escenarios (C) | `f77ec60` |

## 5. Criterio de cierre
- [x] Tests sintéticos de la sección 3 en verde
- [x] `scripts\check.ps1` exit 0
- [x] Invariantes de `AGENTS.md` auditadas
- [x] `docs/PARITY_REMAINING.md` y `docs/CHANGELOG.md` actualizados
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
- Etapa 1 (`78e99be`): `weld_inv_mass_matrix` en `f64` compartida por `solve_island` (`WeldVelCache::inv_k`), `solve_weld` y `solve_weld_position` (`crates/bibites-core/src/physics/{mod.rs,solver.rs}`). Test sintético `tiny_held_pellet_at_long_lever_stays_bounded_and_deterministic` (1 vs 4 hilos bit-exacto). Fingerprint dorado sin cambios (`13596153303087941477`).
- Etapa 2 (`2c46ed7`): `body/mouth.rs` omite el empujón de mordisco cuando `grabbed && desire_grab > 0.0` (`CheckIfTargetIsGrabbed`) y `body/tick.rs` (`resolve_bite`) lo omite cuando `target.body.health.amount <= 0.0` tras el daño. Test sintético `bite_knockback_skips_held_and_zero_health_prey`.
- Etapa 3 (`f77ec60`): `render_zone_preview_image` (400×400) en `editors/scenario_editor.rs`, captura al abrir `EditorSave` y reemplazo de `img.png` en `write_editor_bundle` (`ui/menu/editor.rs`) + `picture` en `emit_save_form` (`ui/ui_runtime/mod.rs`). Test sintético `editor_save_writes_updated_zone_preview_png`.
- Pulido fmt/clippy de tests (`d13fdbc`). `scripts\check.ps1` exit 0 (993+ tests en verde). Invariantes auditadas: sin archivos planos nuevos, sin `testdata/` ni `Here/` commiteados.
