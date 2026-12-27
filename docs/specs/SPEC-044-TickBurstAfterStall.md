# SPEC-044 — TickBurstAfterStall

- **Estado:** cerrada
- **Rama:** `fix/spec-044-tick-burst-after-stall` (desde `develop`)
- **Ítem:** — (reporte del usuario, 2026-12-17: sim de 1600 bibites a x8; los tps saltaron un segundo a ~x20–x50 y cayeron de golpe)

## 1. Objetivo y alcance
Dos objetivos, en este orden:
1. **Tps consistentes y estables:** sin picos por encima de lo que la máquina sostiene y sin caídas bruscas que no vengan del mundo.
2. **Menos consumo de tps:** bajar el coste por tick de un mundo de ~1600 bibites, donde la medición diga que está.

Referencia previa: `SPEC-036` (ráfagas tras un cuadro trabado; cerrada sin corrección por no reproducirse), `SPEC-041` (cadáveres y pellets dormidos) y `SPEC-042` (regla de Minimum FPS, islas grandes, `pool tuner`).

### Auditoría (releída en el código de `develop`, 804c7f7)
- `App::advance` (`app/sim_editors.rs` l. 2764-2900) suma `frame_dt.clamp(0, 0.25) * engine` al acumulador y paga hasta `catchup_cap()` ticks (32–2.000). El margen `room` corta la tanda cuando `spent + tick_cost > room`. Tras la tanda, lo que sobra se tira (`accumulator = 0`).
- Tick solapado (`dispatch_overlapped_ticks`, l. 2958-3010; `tick_overlap::run_batch`): el `room` es `max(1/min_fps - before, overlap_hidden)`. `overlap_hidden` aprende de cualquier cuadro hasta 0,5 s (`note_overlap`, `beside.min(0.5)`), así que **un cuadro trabado ensancha el margen de las tandas siguientes** hasta cientos de ms.
- Los ticks del lote se cuentan en `TimeKeeper` al recogerlo (`join_overlapped_ticks`), con el `wall_time` del cuadro siguiente. `TimeKeeper` lee ventanas de 0,5 s.
- `tick_cost` es una media `0.7·viejo + 0.3·nuevo`. Con ticks que varían (sondeos en línea del `pool tuner` de 65–77 ms frente a 37–43; mundo aligerado por cuerpos dormidos de SPEC-041) la media va por detrás del tick real.
- Autoguardado (`app/tools_hud.rs` l. 1571-1640): `World::to_contents()` y la preparación de la imagen corren en el hilo de la ventana y traban un cuadro (sin medir).
- `--sim-thread` (`app/sim_thread.rs`): tope propio de 0,25 s y tandas de 40 ms; tercera copia de la misma lógica.
- Costes por fase (`docs/PROFILING.md`, «Current hotspots»): physics + body ≈ 85–90 % del tick; `solve` y `narrowphase` crecen con el tamaño de las islas de contacto; `body/pass-b` es el siguiente. El `solve` dentro de una isla es Gauss-Seidel en serie: repartirlo rompe la bit-exactitud.

### Defectos de código (el reporte del usuario es la evidencia; no se mide si el pico existe)
Con 1600 bibites a x8 el tick cuesta decenas de ms y `room` ya corta la tanda, así que la deuda sola no explica un pico de x20–x50. Se corrigen los tres defectos que sí lo permiten, sin decidir cuál lo causó:
- **(a)** `note_overlap` aprende de cuadros trabados de hasta 0,5 s e infla `overlap_hidden`, y con él el `room` de las tandas siguientes.
- **(b)** `tick_cost` es una media `0.7·viejo + 0.3·nuevo` y va por detrás del tick real, así que `room` se pasa tras un tramo barato.
- **(c)** Los ticks del tick solapado se cuentan en el cuadro siguiente: desfase de la ventana de 0,5 s del panel.

Si tras la corrección el pico reaparece, `RUSTIBITES_LOG_FRAMES` sigue disponible y se trata como reporte nuevo.

**Fuera de alcance:** el nivel de la máquina (cambios de ritmo de minutos con todas las fases a la vez, SPEC-042), suavizar la cifra del panel para esconder el síntoma (D4 de SPEC-036), y repartir el Gauss-Seidel de una isla (rompe la bit-exactitud).

## 2. Contratos
- **D1:** Faithful sigue bit a bit: el `state_fingerprint` tras N ticks no cambia, serial ni multihilo, en ninguna etapa. Ninguna etapa usa `--fast-math`.
- **D2:** sin benches ni tests de medición para ver si el pico existe (`user-reports-are-evidence`). Los tests de la etapa 1 son sintéticos con reloj modelo, no benches.
- **D3:** una sola función de ritmo compartida por las tres vías (bucle, tick solapado, `--sim-thread`), con test sobre cada una.
- **D4:** el `TimeKeeper` mide como el juego. Si el pico es un artefacto de cuenta (c), se arregla **cuándo se cuenta cada tick**, no se promedia la cifra.
- **D5:** ninguna etapa baja el tps en régimen estable (x1, x8, x100 con cuadros normales).
- **D6:** reducción de coste (etapa 2) solo con ganancia medida en `PhaseTimings` antes/después y bit-exacta. Si una pieza se atasca, sale a su propia spec y esta sigue sin ella.

## 3. Pruebas
- **Etapa 1** (sintéticos, reloj modelo `model_tick_secs`, sin ventana), en las tres vías: un cuadro trabado no sube `overlap_hidden` ni ensancha el `room`; `tick_cost` pesimista (sube rápido, baja lento) no deja que una tanda se pase tras un tramo barato; cada tick se cuenta en la ventana en que corrió; ninguna ventana supera el objetivo en más de un tick por cuadro; mismo `state_fingerprint` tras N ticks repartidos de formas distintas; régimen estable sin pérdida (D5).
- **Etapa 2:** por cada reducción, test de igualdad bit a bit con el camino anterior y medición de `PhaseTimings` antes/después (`bench --bibites 1600 --preset rich`), como exige `AGENTS.md` para optimizar; el autoguardado sin cuadro largo en el hilo de la ventana.

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | **Ritmo estable.** Corregir (a), (b) y (c): `note_overlap` ignora cuadros trabados y el margen de una tanda tiene techo; `tick_cost` pesimista; cada tick se cuenta en la ventana en que corrió, sin promediar la cifra (D4). Más un tope de deuda por cuadro común al bucle, al tick solapado y a `--sim-thread` (D3). Con sus tests sintéticos | `9e5a895` |
| 2 | **Menos coste por tick.** Autoguardado (`to_contents`) fuera del hilo de la ventana, sondeos del `pool tuner` fuera de cuadros largos y la fase mayor que salga de `PhaseTimings` (`solve`/`narrowphase` en islas grandes, `body/pass-b`). Cada pieza bit-exacta y con antes/después medido (D6) | `dc77d23` |
| 3 | Cierre: registro, changelog, `PARITY_REMAINING.md` si aplica, índice y foco | commit `docs(spec-044): etapa 3` |

## 5. Criterio de cierre
- [x] Tests sintéticos de la sección 3 en verde
- [x] `scripts\check.ps1` exit 0
- [x] Invariantes de `AGENTS.md` auditadas
- [x] `docs/PARITY_REMAINING.md` (si aplica) y `docs/CHANGELOG.md` actualizados
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
Hashes de etapa y notas de auditoría.

### Etapa 1 (2026-12-17)
- `app/pacing.rs`: `FramePace::debt_secs` (un cuadro debe hasta 0,05 s o el doble de lo habitual; 3 cuadros lentos seguidos son el ritmo nuevo; también en `--sim-thread`), `next_tick_cost` (sube rápido, baja lento), `learn_hidden` (los cuadros trabados no enseñan `overlap_hidden`; techo de 0,25 s en el margen). `TimeKeeper::fixed_ticks_spread` cuenta cada tick cuando corrió, nunca antes que el anterior.
- Tests: `pacing` (5), `a_stalled_frame_leaves_no_burst_that_a_time_panel_window_reads_above_the_target` (≤ 2 tps sobre el objetivo, ≤ 6 ticks; bucle y solapado), `a_stalled_frame_does_not_widen_the_room_of_the_batches_after_it`, `the_ticks_of_a_batch_are_counted_when_they_ran`. Siete tests antiguos marcan sus cuadros grandes como habituales (`frame_pace.adopt`), sin tocar umbrales.
- Sin test del worker de `--sim-thread` con una traba real (solo la regla compartida). Sin benches (D2). `check.ps1` exit 0.

### Etapa 2 (2026-12-17)
- **Sondeos del `pool tuner`:** `PoolTuner::hold_probes` / `World::hold_pool_probes`: con el freno puesto no empieza un sondeo nuevo (el que corre sigue). El bucle, el tick solapado y `--sim-thread` lo ponen en cada tick que no es el primero de la tanda, así que solo el tick que el cuadro debe de todos modos puede abrir un sondeo. Tests: `a_held_tuner_starts_no_probe_and_a_released_one_does` y `holding_pool_probes_leaves_the_world_bit_identical` (mismo `state_fingerprint` tras 600 ticks con 4 hilos, con y sin freno alterno). Sin ganancia medible en `PhaseTimings` (el tuner no es una fase): evita que un sondeo de 65–77 ms caiga dentro de una tanda que ya llegó al margen.
- **Autoguardado:** medido, no se toca. `World::to_contents()` con 1600 bibites tarda 2,1 ms con 2.400 pellets y 4,8 ms con 42.000 (perf, 16 hilos): menos que un tick de ese mundo y por debajo de un cuadro, una vez cada varios minutos. Sacarlo del hilo de la ventana obligaría a copiar el mundo (coste parecido) o a parar los ticks varios cuadros. La imagen ya se dibuja en el hilo del autoguardado (SPEC-041 etapa 3).
- **Fase mayor (bench `--bibites 1600 --preset rich --ticks 300 --repeat 3`, perf, sin cambios de código, ms por tick, reps 2-3):** tick 5,0; physics 3,3–3,4 (`solve` 0,70, `bridge-after` 0,40–0,43, `build-eggs+held` 0,44–0,45, `broadphase` 0,36, `narrowphase` 0,30–0,33, `x-order` 0,33–0,36, `build-bibites` 0,29–0,31); body 1,1 (`sweep` 0,60–0,71, `pass-b` 0,38–0,46); sensing 0,30. El perfil es plano: ninguna etapa pasa de 0,8 ms (la rep 1 es de arranque en frío: 6,1 ms). No hay una pieza con ganancia clara que se pueda hacer bit a bit sin tocar el Gauss-Seidel de una isla. El mundo del reporte (ticks de decenas de ms) está limitado por islas grandes, que este bench en mundo disperso no reproduce; medirlo pide un preset con montones (`run_cluster.ps1`, `PROFILING.md`) y es trabajo de una spec propia si el usuario lo pide.
- `check.ps1` exit 0 (1061 tests en `bibites-core`/`view`).

### Etapa 3 (2026-12-17)
- Cierre. `PARITY_REMAINING.md` no aplica (sin cambio de paridad). Invariantes auditadas: sin archivos nuevos, `state_fingerprint` sin cambio (test de igualdad con y sin freno). Fuera de la spec, sin hacer: medir y reducir el coste de las islas de contacto grandes (pide preset con montones, spec propia) y el test del worker de `--sim-thread` con una traba real.
