# SPEC-011 — PelletRotationAndSpawnSpecies

- **Estado:** en curso (reabierta para la etapa 4; la auditoría de la etapa 1 pasó por alto D4)
- **Rama:** `fix/spec-011-pellet-rotation-spawn-species`
- **Ítem:** CORE-P1-2 de `docs/PARITY_REMAINING.md`

## 1. Objetivo y alcance
Verificar y cerrar. El tablero dice que `UpdatePelletRotation` no está conectado y que las filas de spawn no llevan especie, pero el puerto ya tiene el ajuste `pellet_rotation` (`settings.rs:607`), el `freezeRotation` en `body/physics_bridge.rs:533`, tests de despertar de pellets al cambiarlo (`body/tests.rs` ~1487-1514) y el spawner resuelve la especie con `template.game_species_name()` (`world/spawner.rs`). Esta spec comprueba contra `Here/.../SettingScripts/SettingsUpdater.cs` (`UpdatePelletRotation`, l. 112), `SimulationScripts/MatterPellet.cs` y `BibiteScripts/Species.cs` que no queda hueco, cubre con tests lo que falte y corrige el tablero. Si la auditoría encuentra un hueco real (p. ej. cambio en caliente sin poner la rotación a cero, o filas de spawn sin nombre de especie), se corrige aquí como etapa pequeña.
**Fuera de alcance:** UI del interruptor (SPEC-013 si hiciera falta).

## 2. Contratos
- **D1:** cambiar `pellet_rotation` en caliente aplica a los pellets existentes como el `Subscribe` de Unity: `freezeRotation = !pelletRotation` y rotación a cero al desactivar.
- **D2:** la especie de una bibite generada desde plantilla se resuelve con `SpeciesRegistry::find_species_from_template` usando el nombre de especie que el juego usa; sin nombre, comportamiento actual.
- **D3:** el fingerprint dorado no cambia salvo que un test sintético active el ajuste (se anota si cambia).
- **D4 (etapa 4, decisión: fiel al juego):** `pelletRotation` solo actúa sobre los pellets que existen cuando el ajuste cambia (`SettingsUpdater.UpdatePelletRotation`, suscrito sin llamada inicial: `Subscribe(..., false)`). Cada pellet nuevo pasa por `MatterPellet.StartPellet` → `ToggleCollision(pelletCollision)` (`MatterPellet.cs` l. 156, 245-256), que con colisión ON pone `freezeRotation = false` sin mirar `pelletRotation`, y con colisión OFF lo congela. Por tanto, con rotación OFF y colisión ON, los pellets creados después giran. El puerto hoy congela todos (`body/physics_bridge.rs` ~533). Se replica el comportamiento del juego. Hay que confirmar en `Here/` qué ocurre al cargar un save o escenario con `pelletRotation = false` (si el juego lo aplica a los pellets cargados) y replicarlo; si no es determinable, se documenta en `DEVIATIONS.md` y se elige el caso más conservador.

## 3. Pruebas
En `crates/bibites-core/src/body/tests.rs` y `crates/bibites-core/src/world/tests.rs`; solo se escribe lo que no exista:
1. Rotación ON → los pellets giran; OFF → rotación y velocidad angular a cero y congeladas; cambio en caliente en ambos sentidos.
2. Spawn desde plantilla con especie existente → la bibite entra en esa especie; con especie nueva → especie nueva con ese nombre.
3. (Etapa 4) Rotación OFF + colisión ON: un pellet creado después del cambio gira; uno existente al cambiar queda congelado con rotación a cero; con colisión OFF todo pellet nace congelado; `pellet_collision` en caliente ON re-libera la rotación como `ToggleCollision(true)`. Carga de save con rotación OFF según lo que confirme `Here/`.
4. (Etapa 4) Determinismo serial = multihilo con rotación OFF y pellets creados durante la simulación.

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Auditoría de ambos puntos frente a `Here/` y `crates/`; lista de huecos (probablemente ninguno) | sin commit (sin huecos) |
| 2 | Tests que falten (1-2) y corrección de huecos, si los hay | `09505ba` |
| 3 | Cierre: `PARITY_REMAINING.md` (CORE-P1-2) y `CHANGELOG.md` | `512c3e5` |
| 4 | D4: la rotación OFF solo congela los pellets existentes al cambiar el ajuste; los nuevos siguen `ToggleCollision`. Tests 3-4, doc-comment mal colocado en `world/tests.rs`, `CHANGELOG.md` y registro corregidos | — |

## 5. Criterio de cierre
- [ ] Tests sintéticos de la sección 3 en verde
- [ ] `scripts\check.ps1` exit 0
- [ ] Invariantes de `AGENTS.md` auditadas
- [ ] `docs/PARITY_REMAINING.md` y `docs/CHANGELOG.md` actualizados
- [ ] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
Hashes de etapa y notas de auditoría.
- Revisión posterior al cierre: la observación de `ToggleCollision` no es un caso marginal sino la ruta normal de creación de pellets (`StartPellet`), por lo que el puerto difería del juego con rotación OFF. Se reabre con la etapa 4.
- Auditoría (etapa 1, **corregida**: la observación siguiente era un hueco real, ver D4): `MatterPellet.ToggleCollision(true)` pone `freezeRotation = false` sin mirar `pelletRotation`; el puerto mantiene la rotación congelada con el ajuste en OFF (solo se nota al cambiar `pellet_collision` en caliente con la rotación desactivada).
- Tests: `toggling_pellet_rotation_in_a_running_world_freezes_and_frees_the_spin` y `a_template_spawn_joins_the_species_its_template_names` (`world/tests.rs`). `scripts\check.ps1` exit 0. Fingerprint dorado sin cambios.
