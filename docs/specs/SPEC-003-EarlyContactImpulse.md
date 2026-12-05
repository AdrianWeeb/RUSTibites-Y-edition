# SPEC-003 — EarlyContactImpulse

- **Estado:** borrador
- **Rama:** `fix/spec-003-early-contact-impulse`
- **Ítem:** CORE-P0-1 de `docs/PARITY_REMAINING.md`

## 1. Objetivo y alcance
Acercar la respuesta de contacto de los primeros 5 ticks tras el primer contacto en pilas densas de pellets a la de Box2D, y eliminar los lanzamientos/atascos residuales en pilas densas.
Referencia: configuración del solver de Box2D usada por Unity 2D (`Physics2D`: iteraciones de velocidad/posición, `baumgarte`, `velocityThreshold`, warm starting) y colisionadores en `Here/` (`MatterPellet.cs`, `BibitePart`/partes del cuerpo). Rust: `crates/bibites-core/src/physics/{narrowphase,solver,islands}.rs`.
**Fuera de alcance:** paridad bit a bit de trayectorias de contacto (desviación deliberada de `DEVIATIONS.md`: solver propio frente a Box2D); contactos dentro de grupos rígidos de agarre (ver SPEC-004).

## 2. Contratos
- **D1:** el criterio es estadístico/conductual (±10 % de velocidad y desplazamiento en ticks 1-5 frente a un fixture de referencia), no bit a bit. El fingerprint dorado de `synthetic_determinism.rs` **cambiará**: se regenera en la etapa que cambie el solver y se anota el hash nuevo en esta spec y en `docs/CHANGELOG.md`.
- **D2:** el modo Faithful sigue siendo determinista serial = multihilo; ningún cambio introduce dependencia del orden de hilos.
- **D3:** cualquier ajuste se expresa como parámetro del solver documentado con su equivalente de Box2D (nombre y valor), no como constante mágica.

### Decisiones abiertas
1. **Fuente del fixture de referencia (±10 %):** ¿capturas reales del juego (local, `-WithParity`), un mini-harness con Box2D (p. ej. crate `box2d-rs`/`rapier` como aproximación) solo en `tools/`, o valores derivados a mano de la teoría de Box2D? Sin referencia, el criterio no es comprobable en CI.
2. **¿Se acepta romper capturas de paridad existentes** que hoy pasan si mejora el arranque del contacto? (afecta a `-WithParity`).
3. **Alcance de "lanzamientos/atascos":** ¿umbral numérico de "pico extremo" (p. ej. velocidad > k × velocidad máxima de empuje) o solo "sin NaN y sin superar X u/s"?

## 3. Pruebas
Sintéticos en `crates/bibites-core/src/physics/tests.rs` y `crates/bibites-core/tests/synthetic_determinism.rs`:
1. Pila de N pellets en contacto inicial: velocidad y desplazamiento por tick 1-5 dentro de ±10 % del fixture (D1, decisión 1).
2. Pila densa en atasco 300 ticks: ningún pellet supera el umbral de lanzamiento (decisión 3) ni produce NaN.
3. Determinismo 1 hilo vs 4 hilos bit a bit con el solver nuevo.

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Auditoría: parámetros de `Physics2D` en `Here/`/escenas, diferencias con el solver propio (warm starting, orden de restricciones, restitución, umbral de velocidad); fixture de referencia según decisión 1 | — |
| 2 | Test 1 y 2 en rojo + ajuste del solver de arranque de contacto | — |
| 3 | Atascos densos (test 2), fingerprint regenerado y documentado | — |

## 5. Criterio de cierre
- [ ] Tests sintéticos de la sección 3 en verde
- [ ] `scripts\check.ps1` exit 0
- [ ] Invariantes de `AGENTS.md` auditadas
- [ ] `docs/PARITY_REMAINING.md`, `docs/DEVIATIONS.md` (si cambia la desviación del solver) y `docs/CHANGELOG.md` actualizados
- [ ] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
Hashes de etapa y notas de auditoría.
