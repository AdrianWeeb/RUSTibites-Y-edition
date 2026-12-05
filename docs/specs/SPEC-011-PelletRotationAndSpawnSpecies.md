# SPEC-011 — PelletRotationAndSpawnSpecies

- **Estado:** cerrada
- **Rama:** `fix/spec-011-pellet-rotation-spawn-species`
- **Ítem:** CORE-P1-2 de `docs/PARITY_REMAINING.md`

## 1. Objetivo y alcance
Verificar y cerrar. El tablero dice que `UpdatePelletRotation` no está conectado y que las filas de spawn no llevan especie, pero el puerto ya tiene el ajuste `pellet_rotation` (`settings.rs:607`), el `freezeRotation` en `body/physics_bridge.rs:533`, tests de despertar de pellets al cambiarlo (`body/tests.rs` ~1487-1514) y el spawner resuelve la especie con `template.game_species_name()` (`world/spawner.rs`). Esta spec comprueba contra `Here/.../SettingScripts/SettingsUpdater.cs` (`UpdatePelletRotation`, l. 112), `SimulationScripts/MatterPellet.cs` y `BibiteScripts/Species.cs` que no queda hueco, cubre con tests lo que falte y corrige el tablero. Si la auditoría encuentra un hueco real (p. ej. cambio en caliente sin poner la rotación a cero, o filas de spawn sin nombre de especie), se corrige aquí como etapa pequeña.
**Fuera de alcance:** UI del interruptor (SPEC-013 si hiciera falta).

## 2. Contratos
- **D1:** cambiar `pellet_rotation` en caliente aplica a los pellets existentes como el `Subscribe` de Unity: `freezeRotation = !pelletRotation` y rotación a cero al desactivar.
- **D2:** la especie de una bibite generada desde plantilla se resuelve con `SpeciesRegistry::find_species_from_template` usando el nombre de especie que el juego usa; sin nombre, comportamiento actual.
- **D3:** el fingerprint dorado no cambia salvo que un test sintético active el ajuste (se anota si cambia).

## 3. Pruebas
En `crates/bibites-core/src/body/tests.rs` y `crates/bibites-core/src/world/tests.rs`; solo se escribe lo que no exista:
1. Rotación ON → los pellets giran; OFF → rotación y velocidad angular a cero y congeladas; cambio en caliente en ambos sentidos.
2. Spawn desde plantilla con especie existente → la bibite entra en esa especie; con especie nueva → especie nueva con ese nombre.

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Auditoría de ambos puntos frente a `Here/` y `crates/`; lista de huecos (probablemente ninguno) | sin commit (sin huecos) |
| 2 | Tests que falten (1-2) y corrección de huecos, si los hay | `09505ba` |
| 3 | Cierre: `PARITY_REMAINING.md` (CORE-P1-2) y `CHANGELOG.md` | cierre (ver `git log`) |

## 5. Criterio de cierre
- [x] Tests sintéticos de la sección 3 en verde
- [x] `scripts\check.ps1` exit 0
- [x] Invariantes de `AGENTS.md` auditadas
- [x] `docs/PARITY_REMAINING.md` y `docs/CHANGELOG.md` actualizados
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
Hashes de etapa y notas de auditoría.
- Auditoría: D1 y D2 ya cumplidos en el código; ningún hueco. Observación sin corregir: `MatterPellet.ToggleCollision(true)` pone `freezeRotation = false` sin mirar `pelletRotation`; el puerto mantiene la rotación congelada con el ajuste en OFF (solo se nota al cambiar `pellet_collision` en caliente con la rotación desactivada).
- Tests: `toggling_pellet_rotation_in_a_running_world_freezes_and_frees_the_spin` y `a_template_spawn_joins_the_species_its_template_names` (`world/tests.rs`). `scripts\check.ps1` exit 0. Fingerprint dorado sin cambios.
