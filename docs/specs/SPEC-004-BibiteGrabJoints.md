# SPEC-004 — BibiteGrabJoints

- **Estado:** cerrada
- **Rama:** `feat/spec-004-bibite-grab-joints`
- **Ítem:** CORE-P0-2 de `docs/PARITY_REMAINING.md`

## 1. Objetivo y alcance
Que una bibite que agarra a otra bibite reproduzca la unión, el arrastre, la rotura por `breakForce` y el retroceso del juego. Agarrar pellets ya está a paridad.
Referencia: `Here/.../BibiteScripts/BibiteMouth.cs` (creación del joint, `breakForce`, liberación) y `Here/.../PropertiesScripts/GrabbableObject.cs`. El tablero cita `GrabJoint`, que no existe en `Here/`: la etapa 1 fija el tipo de joint 2D real (`FixedJoint2D`/`RelativeJoint2D`/otro) y sus parámetros. Rust: `crates/bibites-core/src/body/mouth.rs`, `crates/bibites-core/src/physics/{solver,islands}.rs`.
**Fuera de alcance:** contactos dentro de grupos rígidos de agarre (siguen excluidos, `DEVIATIONS.md`); cadenas de agarre de más de 2 bibites salvo que la etapa 1 muestre que el juego las trata distinto.

## 2. Contratos
- **D1:** misma ruta de joint que el agarre de pellets cuando el C# no distingue el tipo de objeto agarrado; solo se separa donde `BibiteMouth`/`GrabbableObject` lo hagan.
- **D2:** la rotura se evalúa con la fuerza de reacción del joint según Box2D (`GetReactionForce(1/dt)` frente a `breakForce`), en el mismo punto del tick que en Unity.
- **D3:** ninguna velocidad NaN/inf; si la masa efectiva degenera, se libera el agarre (y se documenta si el juego no lo hace).
- **D4:** determinismo serial = multihilo; el fingerprint dorado solo cambia si el escenario sintético incluye agarres entre bibites (se anota).

### Decisiones (resueltas en la etapa 1)
1. **Tipo de joint:** `FixedJoint2D` (soldadura Box2D, `b2WeldJoint`) para pellets y bibites por igual (`BibiteMouth.TryGrabTarget`); `enableCollision = true`, `breakAction = CallbackOnly`. El solver ya tiene la soldadura rígida con la suavidad de joints de Box2D (`solver.rs`: `JOINT_HERTZ` 60, `JOINT_DAMPING_RATIO` 2): no hay joint elástico que implementar.
2. **Masas:** sí, la presa aporta su masa completa al grupo (es un cuerpo del mismo joint); ya es así en el solver.
3. **Captura real:** no; el cierre se apoya en tests sintéticos (regla del proyecto).

## 3. Pruebas
Sintéticos en `crates/bibites-core/src/body/tests.rs`:
1. Unión: bibite A agarra a B → joint creado, distancia relativa estable N ticks.
2. Arrastre: A acelera; la velocidad de B sigue a la de A según el modelo de masas (decisión 2).
3. Rotura: fuerza aplicada > `breakForce` → liberación en el tick esperado; < `breakForce` → no se libera.
4. Retroceso tras la liberación sin NaN; determinismo 1 vs 4 hilos.

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Auditoría de `BibiteMouth`/`GrabbableObject`: tipo de joint, parámetros, orden en el tick, diferencias con el agarre de pellets | `f429a77` |
| 2 | Tests de unión y arrastre entre bibites (1-2) y arreglos que revelen | `b68d2ca` |
| 3 | Rotura con `breakForce` > 0 y retroceso (3-4) y arreglos que revelen | `b68d2ca` (junto con la etapa 2) |

## 5. Criterio de cierre
- [x] Tests sintéticos de la sección 3 en verde
- [x] `scripts\check.ps1` exit 0
- [x] Invariantes de `AGENTS.md` auditadas
- [x] `docs/PARITY_REMAINING.md` y `docs/CHANGELOG.md` actualizados
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
Hashes de etapa y notas de auditoría.

### Etapa 1 — auditoría (sin código)
**El ítem CORE-P0-2 del tablero está desactualizado: el agarre bibite-bibite ya está implementado; lo que falta son pruebas.**

| Elemento del C# (`BibiteMouth.cs`, `GrabbableObject.cs`) | Rust | Estado |
|---|---|---|
| `TryGrabTarget`: `nHeld < 10`, no repetir presa, `FixedJoint2D` en el holder, `enableCollision` | `body/mouth.rs:160-172`, `physics_bridge.rs:1553` (`n_held_targets`, `is_held`) | portado; tests `bibite_grab_adds_held_target`, `a_holder_can_hold_ten` |
| Ancla en el origen del holder, marco relativo fijado al agarrar | `physics/solver.rs:738-753` (`weld_arms`), `physics_bridge.rs:1405-1417` (`weld_frames`) | portado; tests `a_prey_grabbed_in_the_mouth_is_held_without_jolting`, `a_holder_is_not_pushed_away_by_what_it_holds` |
| `breakForce = breakTorque = jawStrength * max(diet, 0.1) * desireToGrab / nHeld`, reescrito cada tick | `organs::grab_break_force`, `physics_bridge.rs:1378` (con `desire_grab.max(0.15)`) | portado |
| Rotura: reacción del joint > `breakForce` o par > `breakTorque` | `islands.rs:1112-1118` (impulso × `inv_h` en cada subpaso) | portado; **sin test con `break_force > 0`** (todos los tests de física usan `0.0`) |
| `OnLinkBroke`: `Release`, intercambio con el último y `nHeld--` | `physics_bridge.rs:1521-1540` | portado; sin test |
| `ReleaseAndMaybeThrowAllHeldObjects`: lanzamiento y retroceso | `mouth.rs`, tests `a_throw_shares_its_force_...`, `a_throw_of_a_mass_that_overflows_...` | portado |
| `OnDestroy`/muerte: `FreeFromAll`, `OnDeathStatusChange` | `mouth.rs:300-315` (`let_go_on_death`), tests `a_bibite_that_dies_lets_go_of_what_it_holds`, `a_hold_on_a_bibite_that_is_gone_...` | portado |
| Contactos dentro del grupo soldado | `solver.rs:383-392` (`welded`) | portado (fuera de alcance, `DEVIATIONS.md`) |

**Huecos reales** (estado: (a) cerrado, el test `a_weld_gives_way_when_its_reaction_exceeds_the_break_force_and_not_before` en `physics/tests.rs` lo cubre; (b) y (c) sin verificar): (a) sin test de rotura con `breakForce` > 0 (tests 3 y 4 de la sección 3); (b) sin test de arrastre entre dos bibites vivas con masas distintas y de determinismo 1 vs 4 hilos con un agarre bibite-bibite; (c) sin comprobar que la rotura evaluada por subpaso (`inv_h` del subpaso) equivale a la de Box2D 2.4 (un paso de 8/3 iteraciones) para un mismo impulso: se verifica en la etapa 3 con un caso de fuerza constante conocido.
**Plan:** etapa 2 = tests 1-2 entre bibites (y arreglo si fallan); etapa 3 = tests 3-4 y la comprobación (c).


### Cierre
Etapas 2 y 3 en un solo commit (`b68d2ca`): los tests comparten los mismos auxiliares y no se pueden separar sin partir el archivo. **No hizo falta corregir código:** todos los tests nuevos pasaron a la primera, así que el agarre bibite-bibite ya estaba a paridad con el C# y solo faltaba cubrirlo.
Tests (sin `testdata/`):
- `physics/tests.rs`: `two_welded_bibites_of_different_mass_move_as_one_body` (1-2: el par se mueve como un cuerpo de masa `m_a + m_b`, la presa conserva su lugar), `a_weld_gives_way_when_its_reaction_exceeds_the_break_force_and_not_before` (3: con 14 rompe y con 15,8 aguanta; la reacción analítica es `F·m_b/(m_a+m_b)` = 14,9, es decir la reacción por subpaso del solver coincide con la de Box2D 2.4 en ±6 %; resuelve el punto (c) de la auditoría), `after_a_break_the_holder_recoils_free_and_the_held_body_keeps_its_speed` (4: retroceso sin NaN).
- `body/tests.rs`: `a_prey_pulling_away_breaks_the_hold_only_above_the_jaws_strength_and_threads_agree` (3-4: con `grab_break_force` cableado, tirón bajo = 8/8 agarres, tirón muy alto = 0/8, y 1 = 3 = 8 hilos bit a bit).
Fingerprint dorado sin cambios (no se tocó código de producción). `scripts\check.ps1` exit 0.
