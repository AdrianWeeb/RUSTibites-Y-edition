# SPEC-037 — TickThroughputBaseline

- **Estado:** en curso
- **Rama:** `perf/spec-037-tick-throughput-baseline` (desde `develop`)
- **Ítem:** — (petición del usuario: máximo tps estable sin perder el determinismo)

## 1. Objetivo y alcance
Medir bien antes de optimizar: que el bench dé el reparto por fases, la variación entre ticks y la memoria, y que use un mundo con la carga de una partida real. Con esa base, quitar las asignaciones por tick que ya se identificaron y fijar qué otras optimizaciones merecen su propia spec.

### Auditoría (verificado leyendo el código y midiendo)
**Bench actual** (`crates/bibites-cli/src/engine.rs`, `report.rs`):
- `bench` cronometra `world.run(ticks)` entero (`engine.rs` l. 196-198): solo da la media, no el tiempo de cada tick.
- La salida JSON (`RunReport::to_json`, `report.rs` l. 77-100) no lleva las fases; solo la salida de texto imprime `print_phase_table`. `peak_bytes` es siempre `null` (`engine.rs` l. 210).
- El mundo sintético (`prepare_synthetic`, l. 567-581) usa las zonas por defecto y bibites `starter`. Medido con 2000 bibites y 3000 ticks: **termina con 12 pellets y sin huevos**. No pone a prueba pellets, feromonas, zonas ni huevos.
- La orden de `AGENTS.md` (`bench … --seed 12345 --json`) falla: `bench` no acepta `--seed`. `docs/PROFILING.md` cita rutas viejas (`world.rs:2640`, hoy `world/step.rs`).
- Ya existe `tools/profiling/profile.ps1 -Action bench-phases` (matriz población × hilos, desde la salida de texto). Esta spec la amplía; no la sustituye.

**Medido en esta máquina** (perfil `perf`, 16 hilos, sin LTO):
| Caso | tps | Nota |
|---|---|---|
| 2000 bibites, 300 ticks | 218 | — |
| 2000 bibites, 3000 ticks | 145 | física 61 % (narrowphase 31 %, solve 30 %), cuerpo 33 % (`pass-b` 63 % del cuerpo) |
| 2000 → 196 bibites, 30 000 ticks | 227 | memoria privada 33 → 40 MB, estable: sin fugas |

- El afinador del pool terminó en un solo hilo: tick medio 8,18 ms en un hilo y 7,70 ms en el mejor nivel del pool. **El pool gana ~6 %** con 16 hilos.
- `physics/islands.rs` (l. 67-590): unos 30 `Vec` nuevos en cada paso con contactos que sostienen cuerpos. `island_place` ya vive en el scratch, el resto no.
- `world/step.rs`: `reconcile_species_counts` (l. 858-925) y `step_rad_zones` (l. 521, 541) asignan en cada tick.
- El proyecto usa el asignador del sistema (no hay `global_allocator`).

**Lo que NO está verificado:** cuánto cuestan de verdad esas asignaciones (puede ser poco), y el reparto de fases en un mundo con muchos pellets y feromonas.

**Fuera de alcance:** el ritmo de ticks del visor y las ráfagas (SPEC-036); paralelizar más el tick, PGO, cambiar de asignador y `target-cpu`, que tendrán su propia spec si la etapa 2 los justifica; `--fast-math`.

## 2. Contratos
- **D1:** ninguna etapa cambia el estado del mundo: el `state_fingerprint` tras N ticks es igual antes y después, en serie y con varios hilos.
- **D2:** medir no cambia lo que se mide. El tiempo de cada tick se toma en el bench, alrededor de `world.tick()`, no dentro de `bibites-core`. El bench con `--json` sigue dando los mismos campos de hoy, más los nuevos.
- **D3:** salida nueva del bench (texto y JSON): media por fase y subetapa; tiempo de tick p50, p95, p99 y máximo; desviación entre repeticiones; pico de memoria si se puede leer sin dependencias nuevas (si no, sigue `null` y se anota).
- **D4:** un mundo de prueba con carga real, `--preset rich`, generado en código (sin `testdata/`): zonas de plantas que no se agotan en los ticks medidos. Parámetros fijados en la etapa 1: el grupo de zonas por defecto, escalado con el mundo, con fertilidad y biomasa ×10 y radio ×2. Condición medible, en el tamaño de referencia (2000 bibites, 3000 ticks): terminar con al menos tantos pellets como bibites. En mundos pequeños el redondeo del número de zonas no lo permite; allí el test exige ≥ 5 veces los pellets del preset por defecto. El preset por defecto no cambia, para comparar con las cifras anteriores. *Límite medido:* los bibites `starter` no ponen huevos ni emiten feromonas en los ticks medidos (`eggs_end` = 0 con ambos presets); esas fases solo se miden con un `--scenario` real.
- **D5:** una optimización entra solo si su ganancia supera el ruido medido en la etapa 2 (la desviación entre repeticiones), en `PhaseTimings` y en tps. Si no lo supera, se descarta y se anota, como en SPEC-029.
- **D6:** se mide con el perfil `release` y con la máquina en reposo. Las cifras con `perf` sirven para comparar dentro de una misma sesión, no entre sesiones.

## 3. Pruebas
- Etapa 1 (`bibites-cli`): `report::tests::tick_times_use_nearest_rank` (percentiles con tiempos conocidos; un tick lento mueve el máximo, no la mediana); `report::tests::json_keeps_the_old_fields_and_adds_the_detail` (D2-D3); `report::tests::spread_of_repetitions`; `memory::tests::*` (pico de memoria en Windows y Linux); `engine::tests::rich_preset_keeps_pellets` (D4, 500 bibites, 300 ticks); `engine::tests::timed_ticks_match_world_run` (D2: mismo `state_fingerprint` que `World::run`); `args` rechaza `--seed` en `bench`, que se quita de `AGENTS.md`.
- Etapa 3: el `state_fingerprint` serie contra multihilo sigue igual (los tests de `world/tests.rs` que ya usan `set_threads(1)`), más un test del solver de islas que corre dos veces con el scratch reutilizado y compara el resultado con uno nuevo.
- Criterio numérico: `PhaseTimings` de `physics` (subetapas de islas) y de `events-stats` antes y después, sobre la matriz de la etapa 2.

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Bench: tiempos por tick, fases en JSON, memoria, `--preset rich` (D2-D4). Corrige la orden de `AGENTS.md` y las rutas de `PROFILING.md` | `8936951` |
| 2 | Base: matriz de 500, 2000 y 8000 bibites × 1 hilo y automático × preset por defecto y `rich`, en `release`, 3 repeticiones. Registro con las cifras, el ruido y la lista priorizada de candidatos | — |
| 3 | Scratch reutilizado en `islands.rs` y en las asignaciones por tick de `world/step.rs`, solo si la etapa 2 lo justifica (D5) | — |

Si la etapa 2 encuentra que el mayor margen está en el reparto del pool, en PGO o en el asignador, cada uno se abre como spec propia enlazada desde aquí.

## 5. Criterio de cierre
- [ ] Tests sintéticos de la sección 3 en verde
- [ ] `scripts\check.ps1` exit 0
- [ ] Invariantes de `AGENTS.md` auditadas
- [ ] `docs/PARITY_REMAINING.md` (no aplica salvo hallazgo) y `docs/CHANGELOG.md` actualizados
- [ ] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
**Etapa 1 (cerrada, `8936951`).** `bench` cronometra cada tick alrededor de `world.tick()` (`engine.rs`, `fn bench`) y añade `BenchDetail` y `TickTimes` (`report.rs`); `RepeatSpread` da la dispersión del tps con `--repeat` > 1; `memory.rs` lee el pico del proceso (`K32GetProcessMemoryInfo` en Windows, `VmHWM` en Linux). `--preset rich` (`rich_zone_group`): fertilidad y biomasa ×10, radio ×2.
- Medido (perfil `perf`, 16 hilos, 2000 bibites, 3000 ticks): por defecto 155 tps, 12 pellets al final, p50 6,6 ms, p99 9,0 ms; `rich` (×10, radio ×2) 78 tps, 2861 pellets para 1959 bibites, p99 29,8 ms. Con ×4 quedaban 98 pellets. `eggs_end` = 0 en ambos (ver D4).
- Tests nuevos en `bibites-cli`: los de la sección 3. `scripts\check.ps1` exit 0.
- Nota de entorno: el worktree necesita una copia de los assets ignorados de `assets/game/`; sin ellos fallan 3 tests de `bibites-view` que no tienen que ver con esta etapa.
- Invariantes: ningún cambio en `bibites-core` ni en `bibites-view`; `engine.rs` 1.335 líneas.
