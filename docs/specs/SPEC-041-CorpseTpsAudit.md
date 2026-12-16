# SPEC-041 — CorpseTpsAudit

- **Estado:** aprobada (aprobada por el usuario el 2026-12-15)
- **Rama:** `perf/spec-041-corpse-tps-audit` (desde `develop`)
- **Ítem:** — (reporte del usuario: los cadáveres se comen los tps de la simulación)

## 1. Objetivo y alcance
Auditar y, si la medición lo justifica, corregir el coste de los cadáveres en RUSTibites frente a vanilla.

Referencia en `Here/` (ya leída):
- `BibiteBody.Die` (l.764-814): con `corpsesEnabled` el cuerpo **se queda** en el mundo (collider, rigidbody, joints), sin cerebro, y pasa a `CorpseUpdate` (l.611-618) en cada `FixedUpdate`: gasta `metabolism * corpseDecayFactor * dt` hasta que la salud baja de cero y estalla en carne (`ExplodeToMeat`). Sin `corpsesEnabled` estalla al instante.
- `FieldOfView` (l.107-110): cada bibite vivo recorre a los cadáveres de su rango (`seenCorpses`) además de la lista de bibites.
En Rust: `world/step.rs` (`step_death_resolution`, `explode_corpse`), `world/fov.rs:283` (el cadáver no mira, pero sí es visto), `senses.rs` (`add_corpse`, canal de carne y de bibites), `body/params.rs:1020` (`corpse_tick`), carril `dead` de pass-B en `engine.rs`.

Hipótesis a **medir** (no asumidas):
1. Un cadáver cuesta como un bibite vivo en física/broadphase (cuerpo + colisionadores) pero casi nada en cerebro: su coste está en física y en `sensing` de los demás (cada vivo lo ve dos veces: como bibite y como carne).
2. El tiempo de vida del cadáver (decaimiento por metabolismo × `corpseDecayFactor`) es largo, así que se acumulan en mundos con mucha mortalidad (p. ej. Blood Ocean, Red Death).
3. Rust y vanilla coinciden en comportamiento (por eso son «el mismo coste»); la diferencia, si la hay, está en la constante por cadáver, no en la lógica.

**Fuera de alcance:** cambiar la ecología (vida del cadáver, energía): Faithful no se toca. Solo se aceptan optimizaciones bit-exactas o tras `--fast-math`.

## 2. Contratos
- **D1 (medir antes de tocar):** la etapa 1 añade un modo de bench con una fracción fija de cadáveres (p. ej. `bench --corpses <n>` o `--preset graveyard`) y la tabla «antes» por fase de `PhaseTimings` con 0 / 25 / 50 % de cadáveres a población total constante.
- **D2:** una corrección solo entra si el cadáver cuesta más de X % del tick por 1000 cadáveres (X fijado en la etapa 1) y la mejora medida ≥ 10 %, como pidió SPEC-023.
- **D3:** hash Faithful idéntico antes/después (serial y multihilo).
- **D4:** si no hay coste anómalo, se cierra sin cambio de código y se documenta (como SPEC-023/029/036).

## 3. Pruebas
- Test sintético: un mundo con N cadáveres da el mismo hash antes/después de cada optimización.
- Test de cuenta: la tabla de `bench` reporta cadáveres vivos por tick (para que la medición no mienta).
- Criterio de rendimiento: `PhaseTimings` antes/después, mismo mundo, perfil `perf`.

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Instrumentación: `bench` con cadáveres + contador por fase; tabla «antes» (0/25/50 %) | — |
| 2 | Diagnóstico: atribuir el coste (física, `sensing`, pass-B, render) y contrastar con vanilla | — |
| 3 | Corrección (si D2 lo permite) | — |
| 4 | Medición «después», cierre y documentación | — |

## 5. Criterio de cierre
- [ ] Tests sintéticos de la sección 3 en verde
- [ ] `scripts\check.ps1` exit 0
- [ ] Invariantes de `AGENTS.md` auditadas
- [ ] `docs/PARITY_REMAINING.md` y `docs/CHANGELOG.md` actualizados
- [ ] Estado `cerrada` y foco rotado en `docs/specs/README.md`
