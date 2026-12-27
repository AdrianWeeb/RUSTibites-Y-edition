# SPEC-035 — SlowMotionModeToggle

- **Estado:** cerrada
- **Rama:** `feat/spec-035-slow-motion-mode-toggle` (desde `develop`)
- **Ítem:** — (reporte de usuario: por debajo de 1x no se quieren pasos extra)

## 1. Objetivo y alcance
Hacer configurable qué pasa por debajo de 1x, con dos modos: el del juego y uno constante.

### Auditoría (verificado leyendo el código)
**Juego, `Here/`:**
- `TimeController.UpdateTimeScale` (`ManagementScripts/TimeController.cs` l. 80-93): `Time.timeScale = val`. Con `0 < val < 1`, `Time.fixedDeltaTime = base * val`; con `val >= 1`, `base`. Después, `Time.maximumDeltaTime = Time.fixedDeltaTime`.
- `TimeKeeper.FixedUpdate` (`OneUseScripts/TimeKeeper.cs` l. 131-151) cuenta cada `FixedUpdate` como un tick: `tps = fixedFrames / tiempo real` y `stps = tps * Time.fixedDeltaTime`. `simulatedTime` suma `fixedDeltaTime` en cada uno.
- Los sistemas suman `Time.fixedDeltaTime` por `FixedUpdate` (`BibiteBody`, `InternalClock`, `EggHatching`, `BibiteStomach`, etc.). El cerebro usa `brainPeriod = brainTPS / simTPS` (`NEATBrain.cs` l. 81, 88), que no depende de `timeScale`.
- *Semántica de Unity (su documentación; no está en `Here/`):* Unity llama `FixedUpdate` cada `fixedDeltaTime` de tiempo escalado. A 0,5x hace el mismo número de `FixedUpdate` por segundo real que a 1x, y cada uno cubre la mitad de tiempo simulado. Por eso el panel del juego muestra los mismos tps a 0,5x y el doble de `FixedUpdate` por segundo simulado. Esto es lo que el reporte llama «añadir ticks».

**RUSTibites:**
- `bibites-core` implementa el comportamiento del juego (SPEC-001): `World::set_speed` y `tick_stages` (`world/spawner.rs` l. 846-875) hacen `n` pasos de `base * speed` por tick lógico.
- **El visor nunca llama a `set_speed`** (búsqueda en todo `crates/`: solo lo llaman `tests/synthetic_determinism.rs` y la restauración de checkpoints, `spawner.rs` l. 1609). Su velocidad solo escala el acumulador (`app/sim_editors.rs` l. 2797-2799: `accumulator += dt * engine_speed()`), y cada tick es un `World::tick()` de `fixed_dt()`. Ocurre igual en el tick solapado (`dispatch_overlapped_ticks`) y en `--sim-thread` (`app/sim_thread.rs` l. 338-356).
- Por tanto, **el visor ya funciona en modo constante**: a 0,5x hace la mitad de ticks por segundo real, cada uno con un paso de `base`. Su `tps` se lee a la mitad, igual que su `sim/real`. No es el comportamiento del juego, y el modo del juego no se puede elegir.
- Riesgo: un checkpoint con la sección `0x010E` (`spawner.rs` l. 1597-1610) activa el modo del juego en el núcleo sin que el visor lo sepa. Hoy solo los tests escriben esa sección.
- La opción `--slow-motion` **no existe**. Hoy solo hay `--speed X` (`host/cli.rs` l. 308).
- No se puede comprobar en `Here/` (0.6.3.1) que la versión 0.6 de Patreon tenga este interruptor: NO_VERIFICADO.

**Fuera de alcance:** el ritmo de ticks por cuadro (SPEC-036), las velocidades ≥ 1x y el solver.

## 2. Contratos
- **D1:** nuevo `SlowMotionMode { Constant, Vanilla }` en el núcleo, por defecto `Constant`. Es estado de ejecución, como `speed`, no del formato de guardado del juego.
- **D2:** `Constant`: un paso de `base` por tick sea cual sea `speed`. Es lo que hace hoy el visor, convertido en contrato. El fingerprint dorado no cambia.
- **D3:** `Vanilla`: SPEC-001 bit a bit (D2–D5 de SPEC-001, D25).
- **D4:** el visor pasa al núcleo la velocidad del motor (`engine_speed()`, acotada a `[MIN_SPEED, MAX_SPEED]`) y el modo en las tres vías de ticks, en cada cuadro antes de los ticks (en `--sim-thread`, en cada vuelta del hilo). En `Vanilla`, el `tps` del panel cuenta pasos, como `TimeKeeper.FixedUpdate`. Cada tick lógico (de tiempo simulado `base`) dura en tiempo real `base / speed`, así que los pasos por segundo real son los del juego.
- **D5:** la sección `0x010E` del checkpoint solo se escribe en `Vanilla` fuera de 1x o con el ciclo a medias, así que su presencia ya marca el modo y su formato no cambia. Restaurarla pone `Vanilla`, la velocidad y el acumulador; sin la sección se restaura 1x con el acumulador a 0, y el modo queda como lo tenga el mundo que restaura (a 1x con el ciclo vacío los dos modos dan el mismo estado). El visor lo muestra (etapa 2). Los checkpoints en `Constant`, a cualquier velocidad, o a 1x conservan sus bytes.
- **D6 (decidido por el usuario):** el modo se elige de dos formas. En las preferencias, con una casilla propia del visor (el juego 0.6.3.1 no la tiene), **desactivada por defecto** (= `Constant`), guardada en el JSON de preferencias del visor y aplicable en marcha (D7). En la línea de órdenes, con `--slow-motion constant|vanilla`, que manda sobre la preferencia en ese arranque, como `--speed` sobre el control de velocidad.
  - **Dónde va la casilla:** la página de Calibration (`panels/settings_pages.rs`) ya ocupa sus 6 filas. Se añade una segunda página propia, **Simulation** (botón bajo Calibration en la columna de Settings; en la captura, entre «Controls» y «Reset Warnings» hay un hueco de 490 px), hecha con el mismo mecanismo, con una fila: «Vanilla Slow Motion». La fila es un `Def` del visor en `user_settings::DEFS` (como «Use Calibration») y lleva su texto de ayuda.
  - `--slow-motion` manda durante todo el arranque: si se da, la casilla no cambia el modo hasta el siguiente arranque.
- **D7:** cambiar de modo o de velocidad reinicia el ciclo del acumulador, como `set_speed`.

## 3. Pruebas
- `Constant` a 0,5x, 0,3x y 0,1x: 1 paso de `base` por tick, y el mismo `state_fingerprint` que a 1x tras N ticks.
- `Vanilla`: los tests de SPEC-001 siguen en verde; el único cambio es que activan `Vanilla`, ya que el modo por defecto pasa a ser `Constant`.
- Cambio de modo a mitad de partida: determinista y repetible.
- Checkpoint: bytes en `Constant` y a 1x intactos; uno en `Vanilla` restaura modo, velocidad y acumulador.
- Visor, sintético: el modo y la velocidad llegan al núcleo en las tres vías; en `Vanilla` el `tps` cuenta pasos.
- 1 hilo frente a 4 hilos, bit a bit, en ambos modos.

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Núcleo: `SlowMotionMode`, ruta `Constant`, checkpoint (D1–D3, D5, D7) y tests | `e4bf22d` |
| 2 | Visor: selección del modo (D6), conexión en las tres vías y `tps` por pasos (D4) | `ea31b66` |
| 3 | Documentación: `DEVIATIONS.md` (D25 y nueva fila para `Constant`), `USER_GUIDE.md`, `AUDIT_VS_UPSTREAM.md` y `CHANGELOG.md`, que hoy describe SPEC-001 como si el visor la usara | a04d85b |

## 5. Criterio de cierre
- [x] Tests sintéticos de la sección 3 en verde
- [x] `scripts\check.ps1` exit 0
- [x] Invariantes de `AGENTS.md` auditadas
- [x] `docs/PARITY_REMAINING.md` y `docs/CHANGELOG.md` actualizados
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
**Etapa 1 (cerrada, `e4bf22d`).** `SlowMotionMode { Constant, Vanilla }` en `world/mod.rs` (por defecto `Constant`); `World::slow_motion` y `World::set_slow_motion`, que reinicia el ciclo al cambiar de modo. `tick_stages` hace un solo paso de `base` en `Constant` a cualquier velocidad. La sección `0x010E` no cambia de formato: solo se escribe en `Vanilla` y restaurarla pone `Vanilla`.
- Tests nuevos en `synthetic_determinism.rs`: un paso por tick en `Constant` a 0,75x–0,1x con el mismo `simulated_time` que a 1x; fingerprint dorado en `Constant` a 0,3x con 1 y 4 hilos; cambio de modo que reinicia el ciclo y es repetible; checkpoint en `Constant` con los mismos bytes y en `Vanilla` restaurando el modo.
- Los tests de SPEC-001 activan `Vanilla` con el ayudante `vanilla()`; sus aserciones no cambian.
- `scripts\check.ps1` exit 0. Invariantes: sin archivos nuevos en `src/`; `step.rs` 2.701 líneas, `spawner.rs` 1.746, `mod.rs` 1.106.
- El visor no cambia en esta etapa: ya hacía un paso por tick porque no llamaba a `set_speed`.

**Etapa 2 (cerrada, `ea31b66`).**
- **Selección (D6):** nueva página **Simulation** en `panels/settings_pages.rs` (`SIMULATION`, pestaña 4, botón dos pasos bajo «Controls»), con la fila «Vanilla Slow Motion», que es un `Def` del visor (`VanillaSlowMotion`, apagado por defecto) con su ayuda (`settings_pages::help_of`, enlazada en `tooltip::of_user_setting`). `--slow-motion constant|vanilla` (`host/cli.rs`) pasa por `apply_cli_time` y queda en `App::slow_motion_cli`, que manda sobre la casilla en `apply_user_settings` durante todo el arranque.
- **Conexión (D4):** `App::sync_slow_motion` pone el modo y la velocidad del motor (acotada a 0,1–100) en el mundo antes de los ticks de cada cuadro; el tick solapado usa ese mismo mundo. En `--sim-thread`, el modo se fija al enviar el mundo y la velocidad se actualiza en cada vuelta del hilo.
- **`tps` por pasos (D4):** `TimeKeeper::fixed_tick` se llama una vez por paso, con la duración del paso (`App::step_dt`). Los pasos salen de `World::steps_last_tick` en el cuadro, de `Finished::steps` en el tick solapado y de `SimThread::steps` en `--sim-thread`.
- **D5 en el visor:** no aplica. El visor no captura ni restaura checkpoints (búsqueda en `crates/bibites-view`), y el modo se vuelve a fijar en cada cuadro.
- **Tests:** un paso por tick y `tps` a la mitad en `Constant` a 0,5x; en `Vanilla` a 0,5x, 2 pasos por tick, `tps` igual al de 1x y `sim/real` 0,5; tick solapado igual al del bucle en `Vanilla` a 0,3x; `--sim-thread` en `Vanilla`; CLI y casilla; página y botón (sintéticos).
- **No verificado:** los tests de la página contra la captura real del juego (`native_fixture`) se saltan sin `testdata/`; la página no se ha visto en la ventana.
- `scripts\check.ps1` exit 0. Archivos de más de 3000 líneas tocados: `sim_editors.rs` 3.351, `compose.rs` 3.275 y `window.rs` 3.193, todos bajo 3.500.

**Etapa 3 (cerrada, `a04d85b`).** Documentación:
- `DEVIATIONS.md`: D25 limitada al modo `Vanilla`; D32 nueva para `Constant` (por defecto) y cómo volver al juego.
- `VIEWER.md` (tabla de opciones) y `USER_GUIDE.md` (9b): `--slow-motion constant|vanilla` y la casilla de **Settings > Simulation**.
- `AUDIT_VS_UPSTREAM.md` y `CHANGELOG.md`: SPEC-001 queda descrita como el modo opcional `Vanilla`; entrada de SPEC-035.
- `PARITY_REMAINING.md`: no aplica; es una desviación deliberada (D32), no paridad pendiente.
