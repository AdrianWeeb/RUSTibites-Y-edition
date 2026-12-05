# SPEC-003 — EarlyContactImpulse

- **Estado:** cerrada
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

- **D4 (fixture, decisión 1):** oráculo analítico en f64 dentro del propio test: un implementador independiente de `b2ContactSolver`/`b2Island::Solve` de Box2D 2.4 (Gauss-Seidel secuencial, warm start, impulso acumulado con clamp, fricción antes del normal, restitución por `velocityBias`, 5 iteraciones de velocidad, `dt` 1/50). Sin `testdata/`, sin dependencias nuevas, sin capturas. Escenarios: cadena 1D de N círculos (N = 2, 5, 20) golpeada por uno móvil; círculo contra pared estática; cúmulo hexagonal denso. Las fórmulas se contrastan con la fuente de Box2D 2.4 antes de fijar el fixture; lo no contrastado se marca `ASSUMPTION(BOX2D)`. Prueba paridad con el algoritmo de Box2D, no con el juego; el ±10 % frente al juego es verificación local opcional.
- **D5 (capturas de paridad, decisión 2):** se aceptan cambios en las capturas existentes con registro: se anota en §6 qué capturas cambian y que ninguna empeora sus métricas de distribución (D19). Una que empeore se trata como causa raíz, no se relaja el umbral.
- **D6 (lanzamientos/atascos, decisión 3, reformulada dos veces por la medición):** en el barrido de atascos de referencia (`jam_probe`: 225 pellets entre estáticos y un conductor de masa 20 a 20 u/s; espaciados 3,6 a 4,6 (solape ≥ 0,4 u con pellets de diámetro 5; a 5,0 solo se tocan y no hay atasco); materiales sin rebote, fricción, rebote y planta; 300 ticks) el pico de velocidad del port no supera en más del 10 % de D1 (el atasco es caótico: el orden de contactos no es el de Box2D) el máximo que alcanza el oráculo de Box2D 2.4 en el barrido de ese mismo material, ni `max_translation_speed`, y no hay NaN. Motivo: el lanzamiento en atascos densos es la restitución 0,4 y el propio oráculo llega a 3,88 × (planta) y 5,95 × (rebote) la velocidad del conductor, así que ni «k = 2» ni «3 ×» son alcanzables con un solver fiel; una cota dura sería una aproximación con deriva (solo tras flag opt-in, no incluida).

## 3. Pruebas
Sintéticos en `crates/bibites-core/src/physics/tests.rs` y `crates/bibites-core/tests/synthetic_determinism.rs`:
1. Pila de N pellets en contacto inicial: velocidad y desplazamiento por tick 1-5 dentro de ±10 % del fixture (D1, D4).
2. Pila densa en atasco 300 ticks: ningún pellet supera el umbral de lanzamiento (D6) ni produce NaN.
3. Determinismo 1 hilo vs 4 hilos bit a bit con el solver nuevo.

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Auditoría: parámetros de `Physics2D` en `Here/`/escenas, diferencias con el solver propio (warm starting, orden de restricciones, restitución, umbral de velocidad); hallazgos candidatos: orden normal/fricción (aquí normal primero; Box2D 2.4 fricción primero), restitución posterior (`apply_restitution`) frente a `velocityBias`, contactos especulativos (`s > 0`, sin equivalente en 2.4), bloque de 2 puntos (D2); fixture según D4 | — |
| 2 | Test 1 y 2 en rojo + ajuste del solver de arranque de contacto, cada ajuste como parámetro documentado con su equivalente de Box2D (D3) | — |
| 3 | Atascos densos (test 2), fingerprint regenerado y documentado | ver §6 |

## 5. Criterio de cierre
- [x] Tests sintéticos de la sección 3 en verde
- [x] `scripts\check.ps1` exit 0
- [x] Invariantes de `AGENTS.md` auditadas
- [x] `docs/PARITY_REMAINING.md`, `docs/DEVIATIONS.md` (D1/D2/D19, si cambia la desviación del solver) y `docs/CHANGELOG.md` actualizados
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
Hashes de etapa y notas de auditoría.

### Etapa 1 — auditoría y fixture (oráculo `physics/contact_oracle.rs`)
Medido con el oráculo f64 de Box2D 2.4 (`ASSUMPTION(BOX2D)`: fórmulas de `b2ContactSolver`/`b2Island`, no contrastadas con una copia de la fuente), dt 1/30, 9 ticks, mover a 10 u/s contra cadenas de 2/5/20 círculos, círculo contra estático y cúmulo hexagonal:
- **Sin rebote** (fricción 0 o 0,7): el port coincide con el oráculo (cadenas ≤ 0,03 %, pared ≤ 0,03 %); el cúmulo hexagonal difiere 3,4 % (sin fricción) y 5,4 % (con fricción): orden de contactos, no del solver.
- **Con rebote** (restitución 0,4 = pellet de planta, `prefab::PLANT_RESTITUTION`): difiere 29 % (cadena 2), 48 % (cadena 5), 89 % (cadena 20), 45-58 % (hexágono); contra un estático coincide. **Causa localizada: la restitución** (`apply_restitution`, impulso posterior a las iteraciones, estilo v3) frente a `velocityBias` fijado al inicializar el contacto en 2.4. La fricción y su orden no intervienen en estos fixtures (con rebote cero coinciden).
- Test rojo preparado: `bouncing_circles_follow_the_oracle` (`#[ignore]` hasta la etapa 2). Tests verdes: `the_oracle_matches_the_closed_form_of_a_head_on_pair`, `plain_and_gripping_circles_follow_the_oracle`.
- **No cubierto por el oráculo:** cápsulas (bibites), contacto especulativo (hallazgo 3) y bloque de 2 puntos; el oráculo solo tiene círculos.
- **D6, hallazgo:** en un atasco (225 pellets de planta entre estáticos y un conductor de masa 20 empujando a 20 u/s) el propio oráculo de Box2D 2.4 alcanza 1,9 - 2,7 × la velocidad del conductor; el port, 1,0 - 2,1 ×. Con `k = 2` como estaba, el oráculo no pasaría su propio criterio. La sonda es `jam_probe::jam_speed` (`--ignored --nocapture`). D6 queda por reformular (ver el informe de la etapa).

### Etapa 2 — restitución como `velocityBias`
- Parámetro `PhysicsConfig::restitution_velocity_bias` (D3; equivalente de Box2D 2.4: `velocityBias = -restitution * vRel` si `vRel < -b2_velocityThreshold`, umbral = `bounce_threshold` 1.0), por defecto `true`; `false` conserva el impulso posterior (`apply_restitution`, Box2D 3). Solo lo lee el solver rígido de un paso. El sesgo se fija tras integrar fuerzas y antes del warm start (`b2ContactSolver::InitializeVelocityConstraints`).
- Test 1 (`bouncing_circles_follow_the_oracle`) en verde: las diferencias de 29-89 % bajan a las de contacto sin rebote (≤ 5,4 %, orden de contactos del hexágono).
- Test 2 (`a_dense_jam_throws_nothing_past_three_times_the_driver`) rojo en el atasco más denso (pico 3,63 × con espaciado 4,0; oráculo 2,56 ×), `#[ignore]` hasta la etapa 3.
- **Fingerprint dorado regenerado (D1):** `16669489463609345664` → `13596153303087941477` (`synthetic_determinism.rs`); 1 hilo = 4 hilos sigue en verde (`golden_synthetic_world_is_bit_deterministic_across_threads_and_checkpoints`). SPEC-001 conserva el hash antiguo como histórico.
- Rendimiento: no es una optimización; el trabajo neto por contacto es el mismo (un recorrido de inicialización sustituye al de `apply_restitution`). No medido en `PhaseTimings`.

### Etapa 3 — atascos densos y cierre
- Test 2 (`a_dense_jam_throws_no_faster_than_the_oracle_does`) en verde sin tocar el solver: el lanzamiento en atascos densos es la restitución y el oráculo también lo produce (hasta 3,88 × la velocidad del conductor con planta y 5,95 × con rebote); D6 reformulada (barrido denso 3,6-4,6, cota del oráculo + 10 %). Test 3: 1 hilo = 4 hilos bit a bit con el solver nuevo (`golden_synthetic_world_is_bit_deterministic_across_threads_and_checkpoints`, fingerprint `13596153303087941477`).
- Desviación D26 en `docs/DEVIATIONS.md`; CORE-P0-1 retirado de `docs/PARITY_REMAINING.md`.
- Hashes: etapa 1 `708b368`, etapa 2 `109653c`, etapa 3 y cierre: ver `git log` de la rama (`fix(spec-003): etapa 3 - …`).
