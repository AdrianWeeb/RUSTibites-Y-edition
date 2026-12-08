# SPEC-026 — DenseBroadphaseAndGrabCollision

- **Estado:** cerrada
- **Rama:** `fix/spec-026-dense-broadphase-grab-collision` (desde `develop`)
- **Ítem:** — (reporte del usuario: pellets y bibites atraviesan el mismo espacio; bibites agarrados no se sueltan)

## 1. Objetivo y alcance
Resolver las causas abiertas del reporte de falta de colisiones (Bug 1) y agarres persistentes (Bug 3) que no están cubiertas por [SPEC-025](SPEC-025-GrabWeldLaunchAndEditorPreview.md):

1. **Tope de pares en `grid_broadphase` (`crates/bibites-core/src/physics/broadphase.rs`):** Cuando `sweep_broadphase` supera `SWEEP_ABORT_PAIRS` (`50_000` pares AABB), pasa a `grid_broadphase` y, si hay más de `DENSE_PAIR_CAP_MIN_ENTRIES` (`512`) cuerpos, limita cada cuerpo a `DENSE_PAIR_CAP_PER_BODY = 32` pares sólidos (`scratch.dense_cap_hit = true`). En escenas con acumulaciones densas de pellets o bibites, el exceso de pares se descarta y los cuerpos pasan unos a través de otros sin colisionar.
2. **Colisión dentro de grupos de agarre (`crates/bibites-core/src/physics/islands.rs`, `solver.rs`):** Actualmente es una divergencia deliberada en [`docs/PARITY_REMAINING.md`](../PARITY_REMAINING.md) §4 («Collision contacts inside rigid grab groups»), mientras que Unity ([`Here/BibitesAssembly/SimulationScripts/BibiteScripts/BibiteMouth.cs`](../../Here/BibitesAssembly/SimulationScripts/BibiteScripts/BibiteMouth.cs)) crea el `FixedJoint2D` con `enableCollision = true`. Al anular `normal_mass` e impulsos de contacto (`constraint.welded`), lo agarrado atraviesa al captor (Bug 1) y no sale del trigger de la boca (Bug 3). Con la matriz 3×3 del weld en `f64` ([SPEC-025](SPEC-025-GrabWeldLaunchAndEditorPreview.md) etapa 1), se evaluará si mantener la divergencia o habilitar colisiones en agarres sin explosiones de velocidad.

**Fuera de alcance:**
- Lanzamientos por cancelación `f32` en la matriz 3×3 del weld y empujón de mordisco (cubiertos por [SPEC-025](SPEC-025-GrabWeldLaunchAndEditorPreview.md)).
- Pellets pequeños por deterioro (`MatterDecayProcessor` en `pellet.rs` y `min_pellet_size = 0.1` en `settings.rs`, comportamiento equivalente al C# de `Here/`).

## 2. Contratos
- **D1:** En mundos por encima de `SWEEP_ABORT_PAIRS`, no se deben descartar colisiones reales bibite–bibite ni bibite–pellet por un tope fijo de 32 pares por cuerpo; si se mantiene un límite de seguridad en `grid_broadphase`, debe ser suficientemente alto o priorizar pares con bibites sin perder determinismo serial/multihilo.
- **D2:** Antes de cambiar `constraint.welded`, verificar en escenario sintético denso con weld en `f64` ([SPEC-025](SPEC-025-GrabWeldLaunchAndEditorPreview.md)) que habilitar colisión en agarres no reintroduce explosiones de velocidad ni viola el presupuesto de `PhaseTimings`. Si las reintroduce, se documenta explícitamente y se mantiene la divergencia de `PARITY_REMAINING.md` §4.

## 3. Pruebas
- **A (broadphase densa):** Escenario sintético con `> 512` cuerpos y `> 50_000` solapamientos AABB (p. ej. un bibite rodeado de > 32 pellets): antes, el bibite ignora los pellets más allá del par 32; después, todos los pellets en contacto físico reciben respuesta de colisión. Determinismo 1 vs 4 hilos.
- **B (colisión en agarre):** Escenario sintético de bibite sosteniendo un pellet o a otro bibite con `desire_grab >= 0.15`: verificar estabilidad de velocidad (sin picos > 400 u/s) y comportamiento de colisión/separación según la decisión D2.

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Revisar/ajustar `DENSE_PAIR_CAP_PER_BODY` en `grid_broadphase` | `47194f2` |
| 2 | Evaluar colisión en `constraint.welded` (tras `SPEC-025` etapa 1) | `7b1be09` |

## 5. Criterio de cierre
- [x] Tests sintéticos de la sección 3 en verde
- [x] `scripts\check.ps1` exit 0 (en verificación final de lote)
- [x] Invariantes de `AGENTS.md` auditadas
- [x] `docs/PARITY_REMAINING.md` y `docs/CHANGELOG.md` actualizados
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
Etapa 1 (`47194f2`): `grid_broadphase` en `physics/broadphase.rs` ejecuta dos pasadas deterministas cuando `entries.len() > DENSE_PAIR_CAP_MIN_ENTRIES`: la pasada 1 prioriza todos los pares con al menos un `LAYER_BIBITE` bajo `DENSE_BIBITE_PAIR_CAP_PER_BODY = 256` (para que acumulaciones densas de pellets no descarten colisiones reales bibite–pellet o bibite–bibite) y la pasada 2 aplica `DENSE_PAIR_CAP_PER_BODY = 32` al resto (pellet–pellet). Test `dense_world_above_sweep_abort_preserves_all_bibite_pellet_contacts_and_determinism` (589 cuerpos, > 50.000 pares AABB, 48/48 contactos con el bibite, 1 vs 4 hilos bit-exacto).
Etapa 2 (`7b1be09`): D2 resuelta manteniendo la divergencia de `PARITY_REMAINING.md` §4 (`constraint.welded` excluido), ya que aunque `f64` elimina la cancelación numérica del determinante (`SPEC-025`), una soldadura rígida superpuesta (`|anchor| < r_a + r_b`) y un contacto sólido de no-penetración forman un sistema matemáticamente infactible cuyo Gauss-Seidel con warm-start acumula impulso sin cota independientemente de la precisión. Test `held_overlapping_pellet_in_pile_stays_bounded_with_welded_exclusion` (1 vs 4 hilos bit-exacto, sin picos > 400 u/s).
