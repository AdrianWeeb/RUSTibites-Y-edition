# SPEC-001 — SlowMotionSteps

- **Estado:** en curso
- **Rama:** `fix/spec-001-slow-motion-steps`
- **Ítem:** CORE-P0-3 de `docs/PARITY_REMAINING.md`

## 1. Objetivo y alcance
Reproducir el comportamiento del juego por debajo de `1x` de velocidad: hoy el motor solo reproduce pasos fijos mediante `RUSTIBITES_PHYS="<fine>,<subs>"` y no escala con la velocidad.

**Verificado en `Here/` (`ManagementScripts/TimeController.cs`):**
- `baseFixedDeltaTime = 1 / simTPS` (l. 34).
- `UpdateTimeScale(val)` (l. 80-93): `Time.timeScale = val`; si `0 < val < 1`, `Time.fixedDeltaTime = base * val`; si `val >= 1`, `Time.fixedDeltaTime = base`; `maximumDeltaTime = fixedDeltaTime`.
- No hay sub-pasos explícitos en C#: un tick de tiempo simulado (`base`) equivale a `1/val` `FixedUpdate`, cada uno de duración `base * val`. Consistente con `TimeKeeper.FixedUpdate` (`simulatedTime += fixedDeltaTime`).
- Los sistemas por `FixedUpdate` escalan con `Time.fixedDeltaTime` (p. ej. `BibiteBody.cs` l. 572, 593, 614, 648).
- Unity mantiene siempre el mismo solver físico (Box2D 2.4) independientemente de `timeScale`.

**Fuera de alcance:** velocidades `> 1x` (sin cambio, 1 paso por tick); `CheckMinFPS`/`engineTimeScale` (ajuste de rendimiento del host, no de simulación); cambiar el solver de contactos (CORE-P0-1).

## 2. Contratos
- **D1:** `speed` entra como parámetro de configuración de simulación (no por variable de entorno). Valores no finitos o `<= 0` se rechazan en validación (y se acota el mínimo al rango soportado por el juego, a verificar en `TimeController.cs`). Con `speed >= 1` la ruta es idéntica a la actual (`n = 1`, `dt_step = base`, sin trabajo extra y con el fingerprint dorado `16669489463609345664` intacto).
- **D2:** con `0 < speed < 1`, cada tick lógico de duración `base = 1 / simTPS` ejecuta `n = (1.0 / speed).round().max(1.0) as u32` pasos de `dt_step = base / n as f32`. Esto cuantiza velocidades no inversas de entero (p. ej. `0.3` → `n = 3`, `dt_step = base / 3`) y garantiza que `n * dt_step == base` sin deriva de tiempo simulado por tick.
- **D3:** `RUSTIBITES_PHYS` se mantiene como override de depuración y gana sobre `speed` (junto con `ten_steps_for_this_test()` en tests unitarios).
- **D4:** un único solver físico (**Box2D 2.4**, `fine_steps = 1`, `substeps = 1`, `box2d_solver = true`) para todo `0 < speed <= 1`. No se cambia a *soft step* en `speed = 0.1`; el camino *soft step* (`10,10`, `catch_fast_approach`, `speculative_distance = 0.05`) queda exclusivamente detrás de `RUSTIBITES_PHYS` (D3).
- **D5:** enfoque de **`FixedUpdate` completo**: con `0 < speed < 1`, cada uno de los `n` pasos ejecuta la secuencia completa de `tick_stages(dt_step)`, fiel a Unity. `clock.tick()` y `phase_timings.tick_complete()` cuentan ticks lógicos (1 vez por `World::tick()`), mientras `simulated_time` avanza `+ dt_step` en cada paso. En la etapa 1 se auditan los sistemas de `tick_stages` que hoy no reciben `dt` (`step_physics`, `step_rad_zones`, `step_death_resolution`) o que usan contadores de llamadas en vez de acumuladores de tiempo (`step_decay`, throttle de `step_sensing`) frente a `Here/`.

## 3. Pruebas
- Sintéticos (sin `testdata/`), en `crates/bibites-core/tests/synthetic_determinism.rs` y `crates/bibites-core/src/world/tests.rs`:
  1. `speed = 1.0` → mismo fingerprint dorado (`16669489463609345664`).
  2. `speed = 0.5`, `0.25` y `0.3` → `n = 2`, `4` y `3` pasos por tick con `dt_step = base / n` y `simulated_time` acumulado igual a `ticks * base` (± redondeo f32/f64).
  3. `speed = 0.1` → usa Box2D 2.4 (`1,1`) en 10 pasos por tick; con `RUSTIBITES_PHYS` activo, gana el override (D3/D4).
  4. Energía y daño por tick equivalentes (± tolerancia de redondeo f32 acotada) entre `speed = 1` y `speed = 0.5` en un cuerpo aislado sin contactos.
  5. Determinismo: 1 hilo vs 4 hilos bit-exacto con `speed = 0.5`.
- Rendimiento: `PhaseTimings` antes/después a `speed = 1` sin regresión (sin trabajo extra en la ruta por defecto).

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Auditoría de `tick_stages` frente a `Here/` (`step_physics`, `step_decay`, `step_sensing`, `step_rad_zones`, rango mínimo de `speed`) | — |
| 2 | `speed` en la configuración, validación y bucle de `n` pasos con `dt_step = base / n` (ruta `speed >= 1` intacta) | — |
| 3 | Propagar `dt_step` a `step_physics` y ajustar los sistemas con contador de ticks identificados en etapa 1 + tests 1-5 | — |

## 5. Criterio de cierre
- [ ] Tests sintéticos de la sección 3 en verde
- [ ] `scripts\check.ps1` exit 0
- [ ] Invariantes de `AGENTS.md` auditadas (determinismo serial y multihilo)
- [ ] `docs/PARITY_REMAINING.md` (CORE-P0-3) y `docs/CHANGELOG.md` actualizados
- [ ] Estado `cerrada` y foco rotado en `docs/specs/README.md`
## 6. Registro
### Etapa 1 — auditoría (sin cambios de código)
Rango de `speed` en el juego: `minValue = 0.1`, `maxValue = 100` (`TimeController.cs` l. 162-184); `CheckMinFPS` acota por abajo en `min(0.1, target)`. `canGoOutOfBounds = true` permite valores fuera de rango en el slider → D1 acota a `[0.1, 100]`.

| Sistema (Rust) | En C# | Hallazgo | Acción (etapa 2/3) |
|---|---|---|---|
| `step_physics` (`world/step.rs:477`, `body/physics_bridge.rs:868`) | `Physics2D` por `FixedUpdate` con `fixedDeltaTime` | `dt = 1/settings.sim_tps` calculado dentro del puente; no recibe `dt` | pasar `dt_step` explícito |
| `body/tick.rs:519, 1123`, `body/mouth.rs:113` | `Time.fixedDeltaTime` (`BibiteBody`, `BibiteMouth` l. 275, 610) | `dt` derivado de `sim_tps` en cada sitio | sustituir por `dt_step` del contexto |
| `body/tick.rs:740, 1260` (periodo del cerebro) | `NEATBrain.brainPeriod = brainTPS / simTPS` (l. 78-88), estático, **no** escala con `timeScale` | usa `sim_tps` base | debe seguir con `sim_tps` base, no con `dt_step` (cadencia por contador de pasos, como el juego) |
| `step_sensing` (`senses_due_from`, `io_surface.rs:731`) | cadencia por contadores por `FixedUpdate` | contadores por llamada | sin cambio: ejecutar por paso reproduce el juego |
| `step_decay` (`step.rs:2479`) | `MatterDecayProcessor.FixedUpdate` l. 41-52: contador por `FixedUpdate`, `dt = fixedDeltaTime * decayPeriod` | `dt * period` con contador por llamada | sin cambio estructural; recibe `dt_step` |
| `step_rad_zones`, `step_death_resolution` | sin dependencia de `dt` | no reciben `dt` | sin cambio: ejecutar por paso |
| `step_zones` (`Zone.cs` l. 136-158) | `fixedDeltaTime` en producción de pellets y movimiento | recibe `dt` | recibe `dt_step` |
| `clock` / `simulated_time` (`spawner.rs:844-848`) | `TimeKeeper.FixedUpdate`: `simulatedTime += fixedDeltaTime` | `clock.step()` y `simulated_time += dt` por tick | `simulated_time += dt_step` por paso; `clock.step()` por tick lógico |

**Punto a decidir (afecta a D2):** el C# no cuantiza. Con `val = 0.3`, `fixedDeltaTime = 0.3 * base` exacto y Unity ejecuta `1/0.3 = 3.33` pasos por `base` de tiempo simulado. D2 propone `n = round(1/speed)` y `dt_step = base / n` (`0.3` → `n = 3`, `dt_step = 0.333 * base`), lo que **no** coincide con el juego salvo cuando `1/speed` es entero. Alternativa fiel: `dt_step = base * speed` y un acumulador que ejecute pasos al acumular `>= base`. Ambas dejan `speed = 1` intacto y coinciden en `speed = 1/n`.
