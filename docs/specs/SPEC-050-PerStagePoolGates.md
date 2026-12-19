# SPEC-050 — PerStagePoolGates

- **Estado:** cerrada (2026-12-19, sin cambio de comportamiento: la etapa 2 no se escribe; ver §6)
- **Rama:** `perf/spec-050-per-stage-pool-gates`
- **Ítem:** — (petición del usuario: «ataca el pool», en lugar de la parte en serie de `body`)

## 1. Objetivo y alcance

Que cada etapa del tick use el pool solo donde le gana a ir en línea **en esta máquina**, y no por un tamaño fijo medido en otra.

Auditoría (2026-12-17):

- `ParallelGates` (`crates/bibites-core/src/sim.rs`, `SCALED`, l. ~241) fija por etapa desde cuántos elementos usa el pool (`sensing: 384`
  bibites con percepción pendiente, `records: 512`, `bodies: 3000`, `sorts: 4096`, `island_bodies: 512`, …). Se midieron en la máquina de
  referencia.
- El `pool tuner` (`pool_tuner.rs`) elige por tick entre en línea y cuatro niveles del pool. Un nivel multiplica **todos** los tamaños a
  la vez: no puede dejar una etapa en línea y otra en el pool.
- `calibrate` (`calibration.rs`) ajusta cuántos trabajadores usar, desde qué tamaño de mundo paga el pool y en qué nivel empezar. El propio
  código dice que los tamaños de cada etapa no se calibran: `with_profile` (l. ~457) solo toca `pool_bibites`, `pool_bodies` y
  `start_level`.
- Esta máquina (i7-13620H: 6 núcleos P con 2 hilos cada uno y 4 núcleos E, 16 hilos) no tiene calibración guardada
  (`userdata/calibration.txt` no existe).

Medición (Drifting Murfus, 1890 bibites, 300 ticks, binario `release`, ejecuciones intercaladas con la misma carga de fondo; un proceso
ajeno ocupaba un núcleo, así que solo valen las comparaciones entre filas). Columnas de la izquierda: ticks/s; las demás, ms por tick:

| Modo | ticks/s | `sensing` | `body` | `physics` | `build-eggs+held` | `x-order` | `solve` |
|---|---|---|---|---|---|---|---|
| en línea (`--threads 1`, dos tandas) | 122–135 | 0,46–0,50 | 3,1–3,2 | 3,5–3,7 | 0,40 | 0,20–0,22 | 1,35–1,40 |
| pool nivel 0 siempre (`RUSTIBITES_GATES=fixed`, 16 hilos) | 166 | **0,74** | **1,43** | 3,52 | **0,52** | 0,20 | 1,30 |
| pool nivel 0 siempre, 6 hilos | 163 | 0,76 | 1,47 | 3,58 | 0,54 | 0,20 | 1,30 |
| pool nivel 3 siempre (`always`, 16 hilos) | 131 | 0,79 | 1,62 | 4,72 | 0,62 | **0,64** | 1,47 |
| `pool tuner` (por defecto, 16 hilos, dos tandas) | 146–157 | 0,70–0,72 | 1,59–1,84 | 3,69–3,89 | 0,50–0,51 | 0,25–0,26 | 1,28–1,35 |

Lectura:

- **`body` gana con el pool** (3,1 → 1,4 ms): es casi toda la ganancia de 122–135 a 166 ticks/s.
- **`sensing` pierde con el pool** (0,48 → 0,74 ms, +55 %). Murfus tiene ~519 percepciones pendientes por tick, apenas por encima del
  umbral de 384: el reparto cuesta más de lo que ahorra.
- **`build-eggs+held` pierde** (0,40 → 0,52), y **`x-order` en el nivel 3** casi triplica (0,21 → 0,64): ordenar desde cero en el pool
  frente a reparar en serie (ver `SPEC-049`).
- **La física no gana nada con el pool** (3,5–3,7 → 3,5). `solve` se lleva la mayor parte y es asunto de `SPEC-048` (etapa 2), no de
  esta spec.
- 6 hilos rinden lo mismo que 16: los núcleos E y el segundo hilo de cada núcleo P no aportan en este mundo.
- En 300 ticks el `pool tuner` pasa la mitad en línea mientras mide (146–157 frente a 166 del pool fijo). Es el arranque de un `bench`
  corto: en una partida larga se asienta. No es objetivo de esta spec.

Techo de la ganancia en Murfus: poner en línea las etapas que pierden con el pool (`sensing`, `build-eggs+held`) ahorra ~0,4 ms de
~6 ms, un 6–7 %. En mundos más grandes, o en máquinas con otra mezcla de núcleos, el reparto óptimo cambia: por eso se mide en cada
máquina y no se escribe a mano otro tamaño fijo.

Auditoría del 2026-12-19 (contra `develop` con `SPEC-048`, `049`, `051` y `052` integradas; ver el registro):

- **Las mediciones de arriba son anteriores a `SPEC-051` y `SPEC-049`.** `SPEC-051` hace que cada hilo del pool de rayon pida núcleos
  rápidos (`prefer_fast_cores`; antes solo lo pedía el hilo que reparte): puede mover justo lo que la tabla dice de los núcleos E y de «6
  hilos rinden lo mismo que 16». `SPEC-049` arrastra el orden en x también en el barrido (en el pool con el barrido forzado, −24 % a
  −29 % de `x-order`) y `SPEC-048` añade temporizadores anidados. La tabla se **vuelve a medir antes de diseñar nada** (etapa 1) y las
  conclusiones de «Lectura» se revalidan con ella; las filas de arriba quedan como punto de partida, no como dato.
- **Las puertas son 14 tamaños en unidades distintas** (`ParallelGates`, `sim.rs`): `sweep`, `records`, `bodies`, `broadphase`,
  `narrow_pairs`, `due_brains`, `brains`, `sensing`, `scans`, `sorts`, `island_bodies`, `island_constraints` (más `pool_bibites` y
  `pool_bodies`, que ya calibra `calibrate`). `sleep_pellets`, `settle_rotation`, `grid_bodies` y `start_level` **no** son tamaños del
  pool de una etapa y quedan fuera. Cada puerta cuenta una cosa distinta (bibites con percepción pendiente, bodies, pares, islas), así
  que calibrar una etapa exige contar **sus** elementos en cada mundo sintético, no los bibites del mundo.
- **Una puerta solo actúa con el mundo ya en el pool.** Por debajo de `pool_bibites`/`pool_bodies` el tick entero va en línea y ninguna
  puerta de etapa se mira; las puertas deciden qué etapas se quedan en línea **dentro** de un tick del pool. Por eso la calibración por
  etapa se mide con el mundo forzado al pool (`Arm::Pooled`), no entre «en línea» y «pool».
- **`MachineProfile` es `Copy + Eq`** y hoy lleva cuatro campos (`workers`, `pool_bibites`, `pool_bodies`, `start_level`); doce
  `usize` más siguen cabiendo. `with_profile` (`sim.rs`) los aplicaría, y `scaled_by` ya los multiplica por nivel (D3).
- **El comentario de `sorts`** (`sim.rs`, «the x order is sorted from scratch there instead of repaired») quedó desfasado por `SPEC-049`
  y se corrige en la etapa 1.
- **Contador de `calibrate`:** la calibración completa dura «media minuto en un escritorio» (`Config::full`); el paso nuevo no puede
  pasar de +50 % de ese tiempo (D2).
- **Riesgo reconocido:** el techo medido en Murfus es de ~6–7 % (arriba). Si la tabla nueva baja de un 2–3 % de techo en los mundos de
  referencia, la spec se cierra sin cambio de comportamiento con la tabla y la anulación por etapa (etapa 1), sin escribir la etapa 2.

**Fuera de alcance:** el coste de `solve` y del traspaso (`SPEC-048`); el orden en x (`SPEC-049`); la lógica de sondeos del `pool tuner`
(`SPEC-042` etapa 4b, `SPEC-044`); cambiar lo que calcula cualquier etapa.

## 2. Contratos

- **D1 (paridad):** los tamaños de las etapas solo deciden **quién** hace el trabajo, nunca qué se calcula: los ticks en serie y en el pool
  son idénticos bit a bit, se mezclen como se mezclen (invariante de `pool_tuner.rs` y `calibration.rs`). El `state_fingerprint` es el
  mismo con cualquier juego de tamaños. Un tamaño que lo cambie es un defecto de la etapa, no de esta spec.
- **D2 (tamaños por etapa calibrados):** `calibrate` gana un paso por etapa: con los trabajadores ya elegidos y el mundo forzado al pool, en
  mundos sintéticos de varios tamaños, mide el temporizador de cada etapa (los de `PhaseTimings`, con los anidados de `SPEC-048`) con la
  puerta de esa etapa en 1 (siempre en el pool) y en `usize::MAX` (siempre en línea), alternando como el paso de «paisaje» (el coste de
  un mundo sintético deriva), y lo cruza con **cuántos elementos tuvo esa etapa** en ese mundo (los contadores de carga de `bench`: los
  mismos de `load_stats_*`). Guarda el tamaño, en las unidades de la etapa, desde el que el pool gana a ir en línea. Tope de tiempo:
  +50 % de `Config::full`; sin ganancia clara (menos del 8 % de la etapa) conserva el tamaño de `SCALED`.
  `MachineProfile` y `Calibration::to_text` llevan esos tamaños; `with_profile` los aplica. Sin calibración, `SCALED` sigue igual.
- **D3 (niveles relativos):** los niveles del `pool tuner` siguen multiplicando los tamaños, ahora los calibrados: el tuner no cambia.
- **D4 (anulación a mano):** `RUSTIBITES_GATES` acepta, tras el nombre del modo que ya admite (`ParallelGates::from_mode`: `scaled`,
  `scaled:<percent>`, `fixed`, `pooled:<level>`, `sleep:<n>`, …), tamaños por etapa separados por comas, por ejemplo
  `scaled,sensing=2000` o `fixed,sensing=max`, para medir y para tests; `max` es `usize::MAX` (siempre en línea). Un tamaño puesto a mano
  gana a la calibración, como hoy (`BY_HAND` en `calibrated()`). `from_mode` sin sufijo de tamaños se comporta exactamente como hoy.
- **D5 (umbral de ganancia, regla de `SPEC-023`):** con la calibración nueva, al menos un 5 % más de ticks/s en un mundo de referencia de
  §3 y ninguna pérdida mayor del 3 % en otro. (El 10 % por etapa de `SPEC-023` no aplica: aquí la etapa que se toca se pasa de pool a
  línea y su ganancia es la suma de varias etapas.)
- **D6:** sin archivos planos nuevos en la raíz de `src/`; `calibration.rs` (1116 LOC) y `sim.rs` (3223 LOC con sus tests, el 2026-12-19)
  siguen bajo ~3500 LOC de producción: si el código nuevo no cabe, el paso por etapa va a un archivo propio (`calibration/` o
  `gates.rs` bajo un directorio que ya exista), no a `sim.rs`.

## 3. Pruebas

- **Paridad (sintético):** mismo `state_fingerprint` tras N ticks con `SCALED`, con todas las etapas en línea, con todas en el pool y con
  un juego de tamaños calibrados de prueba, a 1 y 4 hilos.
- **Calibración (sintético, sin reloj):** con una máquina simulada (costes por etapa inyectados, como los tests de `pool_tuner`), el paso
  por etapa elige el tamaño esperado; ida y vuelta de `Calibration::to_text` con los campos nuevos; un archivo viejo sin ellos se sigue
  leyendo (tamaños de `SCALED`).
- **Anulación (sintético):** `RUSTIBITES_GATES=scaled,sensing=2000` da `sensing = 2000` y el resto de `SCALED`; nombres desconocidos y
  valores no numéricos se rechazan.
- **Rendimiento:** binario `perf` antes y después, 5 ejecuciones alternas, a 6 hilos y automático, mediana y rango:

  ```powershell
  target\perf\rustibites.exe bench --bibites 2000 --pellets 10000 --preset rich --ticks 300 --repeat 1 --json
  ```

  ```powershell
  target\perf\rustibites.exe bench --bibites 5000 --pellets 10000 --ticks 200 --repeat 1 --json
  ```

  Verificación local opcional, sin commitear: Drifting Murfus con `--scenario`, con la máquina sin carga.

## 4. Etapas

| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Tabla de referencia **re-medida** tras `SPEC-048`/`049`/`051`; anulación por etapa en `RUSTIBITES_GATES` (D4); comentario de `sorts` al día; decisión de seguir a la etapa 2 según el techo medido | `f3c8d4f` |
| 2 | Paso de calibración por etapa (D2), campos nuevos en `MachineProfile` y `Calibration`, aplicación en `with_profile`; tests | no se escribe (techo < D5) |
| 3 | Cierre: tabla re-medida, `PROFILING.md`, índice y changelog | commit `perf(spec-050): etapa 3` (el siguiente a `f3c8d4f`) |

## 5. Criterio de cierre

- [x] Tests sintéticos de la sección 3 en verde
- [x] `state_fingerprint` idéntico con cualquier juego de tamaños (D1)
- [x] Ganancia que cumple D5 (o cierre sin cambio, anotado): cierre sin cambio, ver §6
- [x] `scripts\check.ps1` exit 0
- [x] Invariantes de `AGENTS.md` auditadas
- [x] `docs/PROFILING.md` y `docs/CHANGELOG.md` actualizados
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro

- 2026-12-19: **cierre sin cambio de comportamiento.** Tabla re-medida (binario `perf`, `--repeat 1`, primera pasada con la máquina algo cargada, de ahí tantos ticks/s menos que en la tabla de abajo; rondas alternas, cada puerta en `max` de una en una
  sobre `fixed`; `state_fingerprint` idéntico en todas las celdas: 10830611088511835643 en `rich` 2000 y el de 5000 bibetes igual en todas las filas).
  Las conclusiones de §1 cambian con `SPEC-051`/`049`: **`sensing` ya gana con el pool** (`sensing=max`: −19 % de ticks/s en `rich` 2000 y
  −21 % en 5000), igual que `bodies` (−15 % / −22 %), `sweep` (−7 % / −25 %) y `records` (solo en 5000, −19 %; en `rich` −1 %); `fixed` supera al `pool tuner` (+2 % / +7 %) pero el tuner queda fuera de alcance. Solo `brains`, `sorts`, `scans`,
  `due_brains` e `island_bodies` en línea dan algo, todo dentro del ruido por separado (0–2 %); poniéndolas **todas a la vez** en
  línea (7 rondas alternas, máquina sin carga, mediana de ticks/s, `fixed` frente a `fixed,brains=max,sorts=max,scans=max,due_brains=max,island_bodies=max`):

  | Mundo | Hilos | `fixed` | las cinco en línea | Techo |
  |---|---|---|---|---|
  | `rich` 2000 + 10000 | 6 | 190,8–191,5 | 198,7 | +4 % |
  | `rich` 2000 + 10000 | auto (16) | 182,0–183,2 | 186,0 | +1,5 % |
  | 5000 + 10000 | 6 | 215,0–215,5 | 224,4 | +4 % |
  | 5000 + 10000 | auto (16) | 133,8 | 133,9 | 0 % |

  El techo (cota superior: una calibración por etapa no lo alcanzaría entero, y costaría hasta +50 % de `calibrate`) queda por debajo del 5 % de D5. Por la
  regla de la auditoría, la etapa 2 (D2, D3, campos de `MachineProfile`) no se escribe. Queda hecha la anulación por etapa (D4) y el
  comentario de `sorts`.
- 2026-12-19: etapa 1: `ParallelGates::from_mode` acepta `<modo>,<etapa>=<tamaño|max>` (`with_stage_size`; 14 nombres: las 12 etapas
  más `pool_bibites` y `pool_bodies`; rechaza nombres desconocidos, 0 y no numéricos); test `stage_sizes_by_hand`.
- 2026-12-19: auditoría contra `develop` (con `SPEC-048`, `049`, `051` y `052`): las mediciones de §1 son anteriores a `SPEC-051` y `049` y se
  repiten en la etapa 1; añadidos el recuento de puertas, que solo actúan dentro de un tick del pool, el tope de tiempo de la
  calibración y la salida «sin cambio» si el techo es pequeño. Aprobada por el usuario; la ejecuta su propia sesión.
- 2026-12-17: borrador a partir de la auditoría y las mediciones de §1. Orden de trabajo: después de `SPEC-048` y `SPEC-049`, porque las
  dos cambian el coste de etapas que esta calibra (calibrar antes obligaría a repetirla).
