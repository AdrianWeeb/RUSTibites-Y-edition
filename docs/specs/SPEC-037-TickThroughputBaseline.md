# SPEC-037 — TickThroughputBaseline

- **Estado:** cerrada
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
- Etapa 3: el `state_fingerprint` de la matriz de la etapa 2 (12 casos) sigue igual; `physics::tests::kept_step_buffers_leave_no_trace_in_the_next_scene` (un scratch que ya movió una escena grande y llena da, bit a bit, lo mismo que uno nuevo en la escena siguiente; en un hilo y en el pool, con 1 y con 10 pasos finos).
- Criterio numérico: `PhaseTimings` de `physics` (subetapas de islas) y de `events-stats` antes y después, sobre la matriz de la etapa 2.

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Bench: tiempos por tick, fases en JSON, memoria, `--preset rich` (D2-D4). Corrige la orden de `AGENTS.md` y las rutas de `PROFILING.md` | `8936951` |
| 2 | Base: matriz de 500, 2000 y 8000 bibites × 1 hilo y automático × preset por defecto y `rich`, en `release`, 3 repeticiones. Registro con las cifras, el ruido y la lista priorizada de candidatos | `3f16ada` |
| 3 | Buffers por tick reutilizados en el solver blando (`physics/solver.rs`) y en la unión de trozos del narrowphase (`physics/mod.rs`, `narrowphase.rs`); el cambio de alcance respecto a `islands.rs` y `world/step.rs` se explica en el registro (D5) | `deef85f` |

Si la etapa 2 encuentra que el mayor margen está en el reparto del pool, en PGO o en el asignador, cada uno se abre como spec propia enlazada desde aquí.

## 5. Criterio de cierre
- [x] Tests sintéticos de la sección 3 en verde
- [x] `scripts\check.ps1` exit 0
- [x] Invariantes de `AGENTS.md` auditadas (sin archivos nuevos en la raíz de `src/`; `solver.rs` y `mod.rs` de `physics/` siguen por debajo de ~3500 líneas de producción)
- [x] `docs/PARITY_REMAINING.md` (no aplica: sin hallazgo de paridad) y `docs/CHANGELOG.md` actualizados
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
**Etapa 1 (cerrada, `8936951`).** `bench` cronometra cada tick alrededor de `world.tick()` (`engine.rs`, `fn bench`) y añade `BenchDetail` y `TickTimes` (`report.rs`); `RepeatSpread` da la dispersión del tps con `--repeat` > 1; `memory.rs` lee el pico del proceso (`K32GetProcessMemoryInfo` en Windows, `VmHWM` en Linux). `--preset rich` (`rich_zone_group`): fertilidad y biomasa ×10, radio ×2.
- Medido (perfil `perf`, 16 hilos, 2000 bibites, 3000 ticks): por defecto 155 tps, 12 pellets al final, p50 6,6 ms, p99 9,0 ms; `rich` (×10, radio ×2) 78 tps, 2861 pellets para 1959 bibites, p99 29,8 ms. Con ×4 quedaban 98 pellets. `eggs_end` = 0 en ambos (ver D4).
- Tests nuevos en `bibites-cli`: los de la sección 3. `scripts\check.ps1` exit 0.
- Nota de entorno: el worktree necesita una copia de los assets ignorados de `assets/game/`; sin ellos fallan 3 tests de `bibites-view` que no tienen que ver con esta etapa.
- Invariantes: ningún cambio en `bibites-core` ni en `bibites-view`; `engine.rs` 1.335 líneas.

**Etapa 2 (cerrada, `3f16ada`).** Binario `release` de `d87420f`, i7-13620H (6 núcleos P + 4 E, 16 hilos), Windows 11, 3 repeticiones por caso (semilla fija por repetición). Ticks por caso: 3000 (500 bibites), 1500 (2000), 300 (8000). «auto» = `--threads 0` (16 hilos con el afinador del pool). Carga de CPU antes de cada caso: 0–34 % (D6 no se cumplió del todo: había otra sesión activa; los casos con carga > 15 % se marcan con *).

| Caso | tps (media) | var. entre reps | p50 ms | p99 ms | máx ms | física ms | cuerpo ms | pellets fin | pico MB |
|---|---|---|---|---|---|---|---|---|---|
| 500 · 1 hilo · defecto * | 1665 | 3,1 % | 0,56 | 1,08 | 1,85 | 0,33 | 0,20 | 7 | 16 |
| 500 · 1 hilo · rich | 837 | 6,4 % | 1,16 | 2,24 | 2,68 | 0,79 | 0,24 | 122 | 14 |
| 500 · auto · defecto | 2137 | 22,9 % | 0,31 | 1,12 | 2,66 | 0,22 | 0,14 | 8 | 20 |
| 500 · auto · rich * | 1018 | 46,6 % | 0,61 | 1,36 | 2,27 | 0,44 | 0,14 | 155 | 27 |
| 2000 · 1 hilo · defecto * | 284 | 0,6 % | 3,60 | 5,86 | 6,75 | 2,10 | 1,14 | 23 | 18 |
| 2000 · 1 hilo · rich * | 120 | 2,3 % | 8,05 | 19,75 | 21,74 | 6,09 | 1,23 | 3468 | 24 |
| 2000 · auto · defecto | 272 | 1,2 % | 3,74 | 5,74 | 7,17 | 2,12 | 1,28 | 23 | 38 |
| 2000 · auto · rich | 143 | 1,5 % | 6,81 | 10,66 | 17,54 | 5,07 | 1,45 | 3468 | 56 |
| 8000 · 1 hilo · defecto | 95 | 1,2 % | 10,09 | 17,29 | 19,72 | 5,00 | 4,17 | 338 | 40 |
| 8000 · 1 hilo · rich | 15 | 6,4 % | 60,26 | 131,00 | 137,35 | 53,57 | 5,11 | 56542 | 106 |
| 8000 · auto · defecto * | 174 | 0,9 % | 5,75 | 9,29 | 15,47 | 3,20 | 2,02 | 328 | 68 |
| 8000 · auto · rich * | 29 | 6,6 % | 32,33 | 50,15 | 53,00 | 29,06 | 2,89 | 56542 | 140 |

(p50, p99, máximo y fases: la repetición más rápida de cada caso. Datos crudos fuera del repositorio, en el scratchpad de la sesión.)

- **Determinismo:** en los 6 pares (tamaño × preset), las 3 repeticiones dan el mismo `state_fingerprint` con 1 hilo y con auto (18 de 18). `RUSTIBITES_GATES=exact` y `nosleep` dan la misma huella a 8000 · rich (`5517186621968943654`); la de `scaled` es otra, como corresponde al modo relajado de la capa de reposo (rotación de pellets en reposo, desviación documentada en `pellet_sleep.rs`).
- **Ruido (D5):** 0,6–2,3 % a 2000 bibites y 0,9–6,6 % a 8000. Umbral para aceptar una optimización: ganancia mayor que la variación del caso con el que se mida, y nunca menos del 3 %. Los casos de 500 bibites con auto no sirven como referencia (ver hallazgo 2).
- **Memoria:** pico de 140 MB a 8000 · rich; ninguna señal de crecimiento anómalo.

**Hallazgos, por margen:**
1. **El pool escala poco.** Auto contra 1 hilo: 2000 · defecto −4 % (el pool es más lento), 2000 · rich +19 %, 8000 · defecto +83 %, 8000 · rich +92 %, con 16 hilos. A 8000 · rich, `physics/solve` pasa de 16,3 a 8,7 ms (×1,9).
2. **TPS bimodal en mundos pequeños con auto.** La misma configuración da ≈1400–1600 o ≈2300–2500 tps según la repetición (500 · rich: 737, 1565 y 753; p50 0,31 frente a 0,63 ms). Una segunda tanda de 500 · defecto · auto dio 1465, 1370 y 1411, por debajo de 1 hilo (≈1650). El afinador del pool toma decisiones distintas en ejecuciones iguales: es inconsistencia de TPS, no de estado (las huellas coinciden).
3. **La promoción de la capa de reposo cuesta mucho con muchos pellets.** La subetapa `physics/build-eggs+held` (que incluye la promoción de pellets dormidos, no solo huevos y agarres) cuesta 7,0–10,3 ms a 8000 · rich: 21 % del tick con auto. Con `nosleep` baja a 0 y el tps sube de 27,5 a 30,0 (+9 %), aunque el p99 empeora (53 → 63–65 ms). La capa exacta (`exact`) es la más lenta: 25,4 tps.
4. **Cola de ticks lentos con un hilo.** 2000 · 1 hilo · rich: p99 2,45 × p50; con auto 1,57 ×.
5. **Asignaciones por tick (etapa 3).** No aparecen como subetapa propia; su peso solo se sabrá midiendo el cambio. En los mundos medidos no hay huevos (`eggs_end` = 0).

**Propuesta:** la etapa 3 sigue como está (cambio pequeño, se mide con este bench y se descarta si no supera el umbral). Los hallazgos 1, 2 y 3 se abren como specs propias, por este orden de prioridad: 2 (afecta a la consistencia, que es el objetivo), 3 (margen claro y medible, sin tocar el estado si se optimiza la consulta y no la regla de reposo) y 1 (el de más margen y más trabajo).

### Etapa 3 — buffers por tick reutilizados (medido en `release`, máquina en reposo)
**Qué se midió y por qué cambió el alcance.** Se cambió el asignador global por uno contador, solo en local y sin commitear. Con 8000 bibites `rich` y pool automático, cada tick pide 3436 bloques y 26,2 MB, pero lo que pesa no es el número de llamadas, sino el tamaño: los bloques de 256 KB o más son pocos por tick y casi todos de la misma zona de código. Un caché temporal de bloques grandes ya daba +8-9 % a 8000 `rich` (28,9 → 31,4 tps, 11 010 reutilizaciones en 300 ticks) y 0-1 % a 2000. Una traza de los sitios que piden esos bloques mostró que el bench no pasa por `islands.rs`: sin soldaduras ni agarres usa `solve_soft_step`, y el narrowphase en el pool junta los trozos en un `NarrowOutput` nuevo cada tick. Por eso la etapa se hizo ahí. `islands.rs` solo se usa con `fine_steps > 1`, soldaduras o agarres; se probó una versión con sus buffers persistentes, no movió la medición del bench y se retiró para no dejar código sin ganancia medible. `world/step.rs` (`reconcile_species_counts`, `step_rad_zones`) pide bloques pequeños: queda fuera por D5.

**Qué cambia.**
- `solve_soft_step` guarda sus 14 arrays en `PhysicsScratch::soft_step` (`SoftStepBuffers`) y reutiliza `island_place`, que se deja otra vez todo en `u32::MAX`.
- El narrowphase en el pool escribe cada trozo en `PhysicsScratch::narrow_chunks` (se limpian al empezar, `narrow_phase_into`) y los junta en orden de pares, con `event += base`, directamente en `contacts`, `constraints` y `triggers`. Con un solo trozo, la salida son esas mismas listas. `narrow_phase` (que ya solo servía para esto) se quita.
- Un clon del scratch deja los buffers vacíos: clonar un mundo no los copia.

**Medidas (mismo binario y sesión, 3 repeticiones, dos rondas).**
| Caso (auto) | Antes tps (variación) | Después tps (variación) | Ganancia | Supera el ruido |
|---|---|---|---|---|
| 8000 `rich` | 28,86 / 28,86 (6,3 / 6,8 %) | 35,10 / 34,98 (6,8 / 6,1 %) | +21 % | sí |
| 2000 `rich` | 143,6 / 145,1 (2,5 / 1,8 %) | 163,7 / 163,6 (0,9 / 3,3 %) | +13 % | sí |
| 2000 `rich`, p99 (ms) | 10,5-11,4 | 9,0-10,5 | −8 % | — |
| 2000 por defecto, 1 hilo | 283,8 (etapa 2) | 321,8 (2,0 %) | +13 % | sí |
| 2000 por defecto | 271,8 (etapa 2) | 311,1 (1,2 %) | +14 % | sí |
| 2000 `rich`, 1 hilo | 119,9 (etapa 2) | 136,9 (0,4 %) | +14 % | sí |
| 500 por defecto | 2136,6 (etapa 2, 22,9 %, bimodal) | 1671,3 (1,3 %) | — | no comparable |
| 500 `rich`, 1 hilo | 837,2 (etapa 2) | 873,2 (6,6 %) | +4 % | no |

Las dos primeras filas llevan el binario anterior y el nuevo medidos en la misma tanda; las demás, contra la tabla de la etapa 2. La traza de asignaciones dio 26,0 → 21,0 MB por tick tras el solver blando y a 9,7 MB tras el narrowphase (8000 `rich`), y 2,9 → 0,55 MB a 2000. Una tanda con otra sesión usando unos 3,4 núcleos dio variaciones del 20-75 % y se descartó (D6). 

**Determinismo.** Los 12 casos de la matriz de la etapa 2 (500, 2000 y 8000 bibites × 1 hilo y automático × preset por defecto y `rich`) dan el mismo `state_fingerprint` que en la etapa 2, en cada una de las 3 repeticiones. `cargo test -p bibites-core`: 768 en verde.

**Pendiente de esta etapa.** El caso de 500 bibites por defecto con hilos automáticos era bimodal en la etapa 2 (22,9 %) y ahora no lo es, pero la cifra anterior no se puede comparar: queda dentro del hallazgo 2, que sigue abierto como spec propia.
