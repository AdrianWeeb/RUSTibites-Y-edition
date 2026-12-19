# SPEC-051 — NotificationTpsSpike

- **Estado:** cerrada
- **Rama:** `fix/spec-051-notification-tps-spike` (desde `develop`)
- **Ítem:** — (reporte del usuario, 2026-12-18: al llegar una notificación del sistema de Windows los tps se disparan; los fps no se ven afectados)

## 1. Objetivo y alcance
Que una notificación de Windows (o cualquier trabazón corta del sistema) no mueva la cifra de tps hacia arriba, ni en el bucle simple, ni en el tick solapado (ruta por defecto), ni en `--sim-thread`. Referencia previa: `SPEC-036` (ráfagas tras un cuadro trabado), `SPEC-044` (deuda por cuadro acotada, ticks contados cuando corrieron).

### Auditoría (código de `develop`, `d9b7df7`)
El reporte es la evidencia y se toma como **tps reales**: la simulación corre más ticks, no es una cifra mal contada. Si es real, algo le quita ticks de forma habitual y la notificación lo libera. Lo que la lectura del código establece:
- **Solo un hilo pide cores rápidos.** SPEC-047 3a y SPEC-046 llaman a `bibites_sysprobe::prefer_fast_cores()` (`SetThreadPriority` por encima de lo normal y `SetThreadInformation` con `THREAD_POWER_THROTTLING` desactivado, es decir, sin EcoQoS) en el hilo del tick solapado (`tick_overlap.rs` l. 164) y en el de `--sim-thread` (`sim_thread.rs` l. 338). Ese hilo solo **orquesta**: el trabajo del tick (`rayon::scope` y `par_iter` en `physics/mod.rs`, `physics/islands.rs`, `body/tick.rs`, `body/store.rs`, `pellet.rs`) corre en los hilos del **pool global de rayon**, y no hay `ThreadPoolBuilder`, `build_global` ni `start_handler` en todo el repositorio: esos hilos nacen con prioridad normal y sujetos al ahorro de energía de Windows 11.
- **Por qué tendría que ver con una notificación.** Windows decide dónde y a qué frecuencia corren los hilos sin opt-out según la actividad del proceso y del sistema (EcoQoS, núcleos E de una CPU híbrida, estacionamiento de núcleos). Una notificación despierta shell, DWM y audio y cambia ese reparto un momento: los hilos del pool, que hasta entonces corrían a medio gas, suben. Los fps no cambian porque el dibujo y el `present` no dependen del pool.
- **El tick tarda lo que tarde el hilo más lento del pool.** El `rayon::scope` espera al último trozo; un solo worker en un núcleo E o frenado alarga todo el tick (el comentario de SPEC-047 3a ya mide que un tick cuesta el doble en un núcleo E).
- **`pool tuner` (SPEC-042).** Decide por sondeo cuándo conviene el pool; aprende en las condiciones de cada momento, así que un cambio de reparto del sistema mueve sus decisiones y con ellas el coste por tick.
- **Reloj.** Aparte, el cuadro se mide con `get_frame_time()` de macroquad 0.4.16 (`SystemTime`, no monótono, tomado antes del `swap`; `lib.rs` l. 802) mientras que los ticks usan `Instant`. No explica un pico de ticks reales, pero deja la cifra a merced del reloj de pared; se endurece como defensa (etapa 2).

El reporte indica el síntoma; la causa concreta por el código es la asimetría de arriba. Si tras la etapa 1 el pico persiste, se trata como reporte nuevo con `RUSTIBITES_LOG_FRAMES`.

**Fuera de alcance:** el coste por tick de la física (SPEC-048/049/050), suavizar la cifra del panel para esconder el síntoma (D4 de SPEC-036 y SPEC-044), y cualquier cambio de la simulación.

## 2. Contratos
- **D1:** Faithful bit a bit: `state_fingerprint` tras N ticks no cambia, serial ni multihilo. La prioridad y el EcoQoS de un hilo no cambian ningún resultado. Nada en `bibites-core/src/physics/` ni `body/physics_bridge.rs` (SPEC-048); el pool se configura en el arranque del visor y del CLI.
- **D2:** sin benches ni tests de medición para ver si el pico existe. Los tests son sintéticos.
- **D3:** **todos los hilos que ejecutan trabajo del tick piden lo mismo que el hilo que lo orquesta.** El pool global de rayon se construye una vez, antes de su primer uso, con `start_handler` que llama a `bibites_sysprobe::prefer_fast_cores()` (el `unsafe` sigue solo en `bibites-sysprobe`). Mismo número de hilos que hoy (`RAYON_NUM_THREADS` se respeta).
- **D4:** donde el SO no lo ofrezca (no Windows, llamada rechazada) el pool arranca igual y sin error; se anota una vez en el registro de diagnóstico (SPEC-046).
- **D5:** régimen estable sin pérdida: ningún camino baja el tps de un run sin notificaciones (x1, x8, x100).
- **D6 (defensa, etapa 2):** el cuadro se mide con `Instant` (`FrameClock`), y un `frame_dt` no finito, negativo o cero no da deuda ni avanza `wall_time`. Con un solo reloj monótono `wall_time` es el tiempo real transcurrido, así que el denominador de `tps` ya no puede ser menor que él: no hace falta un `max(sello, real)` aparte ni acotar la deuda en segundos simulados (se descartan al implementar).

## 3. Pruebas
- **Etapa 1** (sintéticos): el pool global lo construye una función única que aplica el `start_handler` a cada hilo (test con un contador de llamadas y un pool de N hilos: N llamadas); es idempotente si ya existe un pool; un `RAYON_NUM_THREADS` dado se respeta; mismo `state_fingerprint` tras N ticks con 4 hilos, con el pool nuevo y con el antiguo; el `start_handler` que falla no impide arrancar.
- **Etapa 2** (reloj modelo que puede mentir, sin ventana, en bucle, tick solapado y `--sim-thread`): un `frame_dt` que subestima (mitad, cero, negativo) no hace que ninguna ventana de 0,5 s lea más de un tick por cuadro sobre el objetivo; el reloj del cuadro nunca da un valor negativo; régimen estable igual que antes (D5).

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | **Pool de rayon con los mismos permisos que su hilo.** Construir el pool global con `start_handler` → `prefer_fast_cores()` (D3, D4), en el arranque de la ventana (el CLI y sus benches quedan como están, para que las cifras históricas sigan siendo comparables). Con sus tests | `bfc6a2e` |
| 2 | **Defensa del reloj.** `FrameClock` (`Instant`) para el cuadro y `frame_dt` anómalo sin deuda (D6). Con sus tests | `106d823` |
| 3 | Cierre: registro, changelog, índice y foco | commit `docs(spec-051): cierre` |

## 5. Criterio de cierre
- [x] Tests sintéticos de la sección 3 en verde
- [x] `scripts\check.ps1` exit 0
- [x] Invariantes de `AGENTS.md` auditadas
- [x] `docs/PARITY_REMAINING.md` (si aplica) y `docs/CHANGELOG.md` actualizados
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
Hashes de etapa y notas de auditoría.

### Etapa 1 (2026-12-18)
- `world/pool_init.rs`: `install_global_pool` construye el pool global de rayon con `start_handler`; `host::run` lo llama con `prefer_fast_cores()` antes del primer uso. Tests: hook en cada hilo y tamaño conservado, segunda instalación sin efecto, `a_pool_with_a_start_hook_leaves_the_world_bit_identical` (mismo `state_fingerprint`, 300 ticks, 4 hilos).
- El CLI y sus benches no cambian (cifras históricas comparables).

### Etapa 2 (2026-12-18)
- `pacing::FrameClock` (`Instant`): el bucle de la ventana mide cada iteración con él en vez de `get_frame_time()`. Tests: reloj nunca negativo; `frame_dt` NaN/infinito/negativo/cero sin deuda. No se añadió `max(sello, real)` ni deuda en segundos simulados: con un reloj monótono `wall_time` ya es el tiempo real.

### Etapa 3 (2026-12-18)
- `check.ps1` exit 0. Primer intento: solo rustfmt; segundo: 4 tests de UI fallaban por faltar `assets/game/` en el worktree (copiado del checkout principal, ignorado por git); pasan.
- No medido: la causa (hilos del pool sin petición de cores rápidos) es una hipótesis de código, apoyada por la medición de SPEC-047 (núcleo E ~1.050 µs/tick frente a P ~700 µs). Si el pico persiste, reporte nuevo con `RUSTIBITES_LOG_FRAMES`.
