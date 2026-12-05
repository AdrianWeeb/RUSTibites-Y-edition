# SPEC-004 — BibiteGrabJoints

- **Estado:** borrador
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

### Decisiones abiertas
1. **Tipo de joint y modelo:** si el juego usa un joint elástico (frecuencia/amortiguamiento) y el solver propio solo tiene unión rígida, ¿se implementa el joint elástico o se aproxima con rígido + desviación documentada?
2. **Masas:** ¿la bibite agarrada aporta su masa completa al grupo (como en Box2D) aunque esté viva y moviéndose? Afecta a la velocidad de arrastre.
3. **¿Hace falta captura real** de una bibite arrastrando a otra para cerrar, o basta la verificación sintética derivada del C#?

## 3. Pruebas
Sintéticos en `crates/bibites-core/src/body/tests.rs`:
1. Unión: bibite A agarra a B → joint creado, distancia relativa estable N ticks.
2. Arrastre: A acelera; la velocidad de B sigue a la de A según el modelo de masas (decisión 2).
3. Rotura: fuerza aplicada > `breakForce` → liberación en el tick esperado; < `breakForce` → no se libera.
4. Retroceso tras la liberación sin NaN; determinismo 1 vs 4 hilos.

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Auditoría de `BibiteMouth`/`GrabbableObject`: tipo de joint, parámetros, orden en el tick, diferencias con el agarre de pellets | — |
| 2 | Unión y arrastre (tests 1-2) | — |
| 3 | Rotura y retroceso (tests 3-4) | — |

## 5. Criterio de cierre
- [ ] Tests sintéticos de la sección 3 en verde
- [ ] `scripts\check.ps1` exit 0
- [ ] Invariantes de `AGENTS.md` auditadas
- [ ] `docs/PARITY_REMAINING.md` y `docs/CHANGELOG.md` actualizados
- [ ] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
Hashes de etapa y notas de auditoría.
