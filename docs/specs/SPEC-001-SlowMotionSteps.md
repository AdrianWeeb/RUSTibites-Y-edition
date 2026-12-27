# SPEC-001 — SlowMotionSteps

- **Estado:** cerrada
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
- **D1:** `speed` entra como parámetro de configuración de simulación (no por variable de entorno). Valores no finitos o `<= 0` se rechazan en validación y se acota al rango del juego `[0.1, 100]` (verificado en etapa 1, `TimeController.cs` l. 162-184). Con `speed >= 1` la ruta es idéntica a la actual (`n = 1`, `dt_step = base`, sin trabajo extra y con el fingerprint dorado `16669489463609345664` intacto).
- **D2:** con `0 < speed < 1`, cada paso usa exactamente `dt_step = base * speed` (fiel a `Time.fixedDeltaTime` en Unity). `World` mantiene un acumulador adimensional `slow_step_acc: f64` (serializado en `SimSnapshot`, reseteado a `0.0` al cambiar `speed`): cada `World::tick()` suma `1.0` y ejecuta `tick_stages(dt_step)` mientras `acc + 1e-6 >= f64::from(speed)`, restando `f64::from(speed)` con suelo `0.0` en cada paso.
  - Para divisores exactos (`0.5`, `0.25`, `0.1`): siempre `2`, `4`, `10` pasos por tick.
  - Para velocidades no inversas de entero (p. ej. `0.3`): patrón `3, 3, 4` pasos por tick (`10` pasos = `3 * base` cada 3 ticks, sin deriva acumulada).
  - **Tolerancia (única desviación, `docs/DEVIATIONS.md` D25):** dentro del acumulador, una `speed` a menos de `1e-3` de `1/n` cuenta como `1/n` exacto (`0.3333` → siempre 3 pasos); `dt_step` y `speed()` conservan el valor original.
  - Para `speed >= 1.0`: ruta rápida directa (`1` paso con `dt_step = base`, sin tocar el acumulador).
- **D3:** `RUSTIBITES_PHYS` se mantiene como override de depuración y gana sobre `speed` (junto con `ten_steps_for_this_test()` en tests unitarios).
- **D4:** un único solver físico (**Box2D 2.4**, `fine_steps = 1`, `substeps = 1`, `box2d_solver = true`) para todo `0 < speed <= 1`. No se cambia a *soft step* en `speed = 0.1`; el camino *soft step* (`10,10`, `catch_fast_approach`, `speculative_distance = 0.05`) queda exclusivamente detrás de `RUSTIBITES_PHYS` (D3).
- **D5:** enfoque de **`FixedUpdate` completo**: con `0 < speed < 1`, cada uno de los `n` pasos ejecuta la secuencia completa de `tick_stages(dt_step)`, fiel a Unity. `clock.tick()` y `phase_timings.tick_complete()` cuentan ticks lógicos (1 vez por `World::tick()`), mientras `simulated_time` avanza `+ dt_step` en cada paso. En la etapa 1 se auditan los sistemas de `tick_stages` que hoy no reciben `dt` (`step_physics`, `step_rad_zones`, `step_death_resolution`) o que usan contadores de llamadas en vez de acumuladores de tiempo (`step_decay`, throttle de `step_sensing`) frente a `Here/`.

## 3. Pruebas
- Sintéticos (sin `testdata/`), en `crates/bibites-core/tests/synthetic_determinism.rs` y `crates/bibites-core/src/world/tests.rs`:
  1. `speed = 1.0` → mismo fingerprint dorado (`16669489463609345664`).
  2. `speed = 0.5`, `0.25`, `0.1` → exactamente `2`, `4`, `10` pasos por tick con `dt_step = base * speed`; `speed = 0.3` → patrón `3, 3, 4` en 3 ticks (10 pasos totales, `simulated_time == 3 * base` ± redondeo f32/f64) y checkpoint/resume bit-exacto a mitad del ciclo (tick 1).
  3. `speed = 0.1` → usa Box2D 2.4 (`1,1`) en 10 pasos por tick; con `RUSTIBITES_PHYS` activo, gana el override (D3/D4).
  4. Energía y daño por tick equivalentes (± tolerancia de redondeo f32 acotada) entre `speed = 1` y `speed = 0.5` en un cuerpo aislado sin contactos.
  5. Determinismo: 1 hilo vs 4 hilos bit-exacto con `speed = 0.5`.
- Rendimiento: `PhaseTimings` antes/después a `speed = 1` sin regresión (sin trabajo extra en la ruta por defecto).

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Auditoría de `tick_stages` frente a `Here/` (`step_physics`, `step_decay`, `step_sensing`, `step_rad_zones`, rango mínimo de `speed`) | `06127d7` |
| 2 | `speed` en la configuración, validación `[0.1, 100]` y acumulador `slow_step_acc` con `dt_step = base * speed` (D2; ruta `speed >= 1` intacta) | — |
| 3 | Propagar `dt_step` a `step_physics` y ajustar los sistemas con contador de ticks identificados en etapa 1 + tests 1-5 | `2cec9ce` |

## 5. Criterio de cierre
- [x] Tests sintéticos de la sección 3 en verde
- [x] `scripts\check.ps1` exit 0
- [x] Invariantes de `AGENTS.md` auditadas (determinismo serial y multihilo)
- [x] `docs/PARITY_REMAINING.md` (CORE-P0-3) y `docs/CHANGELOG.md` actualizados
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`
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

**Decisión (resuelta en D2, spec aprobada):** se adopta la alternativa fiel (`dt_step = base * speed` + acumulador), descartando la cuantización `n = round(1/speed)`. Contexto: el C# no cuantiza.

### Etapa 2 — `speed` y bucle de pasos
- `World::set_speed` / `speed()` (rango `[MIN_SPEED, MAX_SPEED] = [0.1, 100]`, rechaza no finitos; cambiar de valor reinicia `slow_step_acc`). `speed` es estado de ejecución del `World` (como `Time.timeScale`), no un campo de `SimSettings` (no forma parte del formato de guardado del juego).
- `tick_stages` cuenta el tick lógico (`clock.step()`, `tick_complete()`) y ejecuta `fixed_update(dt)` una vez (`speed >= 1`, `dt = base`) o mientras lo permita el acumulador (`dt = base * speed`); `simulated_time += dt` por paso. `steps_last_tick()` expone los pasos del último tick (observacional).
- Checkpoint: sección de extensión `CHECKPOINT_SLOW_MOTION_TAG = 0x010E` (`speed: f32`, `slow_step_acc: f64`), escrita solo fuera de `1x`: los checkpoints a `1x` conservan sus bytes y la versión de `SimSnapshot` no cambia; sin la sección se restaura `1x`.
- Pendiente para etapa 3: los cuerpos y `step_physics` siguen derivando `dt` de `sim_tps` dentro de cada paso (ver tabla de etapa 1), así que por debajo de `1x` aún no son fieles.
- Tests (`synthetic_determinism.rs`): rango de `speed`; patrones `2/4/10` y `3,3,4` (`0.75` → `1,1,2`); `simulated_time` bit a bit por paso y `clock.tick()` lógico; reinicio del ciclo al cambiar `speed`; fingerprint dorado intacto tras `0.5 → 1`; 1 vs 4 hilos a `0.5`; bytes de checkpoint a `1x` intactos; resume bit-exacto a mitad de ciclo (`0.3`, tick 1).

### Etapa 3 — `dt_step` en cuerpos y física
- `SimSettings::step_scale` (runtime, no serializado; `1.0` fuera de un paso lento) y `SimSettings::step_dt() = (1 / sim_tps) * step_scale`. `tick_stages` pone `step_scale = speed` durante los pasos lentos y lo devuelve a `1.0` al terminar el tick. `step_dt()` sale bit a bit igual que `dt_step = base * speed`.
- Los 4 sitios que derivaban `dt` de `sim_tps` usan `step_dt()`: `body/tick.rs` (pase A y entorno de órganos), `body/physics_bridge.rs` (paso físico) y `body/mouth.rs` (daño por mordisco). El periodo del cerebro (`tick.rs` 740/1260) sigue con `sim_tps` base, como `NEATBrain.brainPeriod`.
- Test 4 (reformulado): la equivalencia de energía entre `1x` y `0.5x` con un cerebro activo no es exigible: los contadores del cerebro cuentan pasos (fiel al juego), así que a `0.5x` el cerebro corre el doble de veces por segundo simulado. Se sustituye por una igualdad exacta: 1 tick a 30 TPS y `0.5x` (2 pasos de 1/60 s) deja al cuerpo bit a bit igual que 2 ticks a 60 TPS y `1x` (energía, posición, velocidad; el cerebro no corre en el cuerpo de prueba). Falla (rojo) si los cuerpos vuelven a usar `1/sim_tps`.
- Test 3: `PhysicsConfig::default()` ya es Box2D 2.4 (`1,1`) sin override; `0.1x` ejecuta 10 pasos por tick (tests de etapa 2) y `RUSTIBITES_PHYS` sigue ganando (sin cambios en `physics/mod.rs`).
- Observación (fuera de alcance): en el cuerpo de prueba el gasto por paso crece ~`dt²` entre `sim_tps` 30 y 60 (0.308 frente a 0.084 por tick); no depende de `speed` ni de este cambio, y queda anotado para auditar contra `BibiteBody.cs`.
