# SPEC-042 — TpsConsistencyAndRunProfile

- **Estado:** cerrada (2026-12-17; etapas 1-4b hechas)
- **Rama:** `perf/spec-042-tps-consistency` (desde `develop`)
- **Ítem:** — (reporte del usuario: tps inconsistentes en todas las partidas; forma de ejecutar el juego sin estandarizar)

## 1. Objetivo y alcance
Separar «algo se come los tps» de «lo estoy ejecutando mal». Dos partes:
- **A. Perfil de ejecución estándar:** definir y documentar una receta única (perfil de build, flags, modo de simulación, `Minimum FPS`, hilos) para medir y para jugar, y que el visor **avise en el registro/título** de en qué perfil corre.
  - Pista fuerte: el `rustibites-view.exe` que había abierto estaba en `target\debug\` (perfil `dev`, no `release`): puede explicar parte de la inconsistencia y también contaminar mediciones (p. ej. el `frames.log` de SPEC-040 si salió de ese binario).
  - Ya conocido: `Minimum FPS = 5` fija los 5 fps a x10/x100 (SPEC-023, etapa 7); `--sim-thread` tiene un modo lento intermitente sin causa (SPEC-023, etapa 8); SPEC-036/037 no reprodujeron los picos.
- **B. Inconsistencia en sí:** con el perfil estándar, registrar tps por ventana en partidas largas y localizar la fuente de la varianza (modo lento intermitente, `join`, GC/asignaciones, cadáveres de SPEC-041).

**Fuera de alcance:** cambiar la simulación; el coste de cadáveres (SPEC-041).

## 2. Contratos
- **D1:** la receta estándar vive en `docs/PROFILING.md` (un dato, un sitio) y el README la enlaza.
- **D2:** toda medición de las specs 040–042 declara perfil, hilos y flags.
- **D3:** Faithful bit-exacto; el aviso de perfil no altera el estado del mundo.
- **D4 (lanzadores, alcance añadido el 2026-12-15 a petición del usuario):** dos lanzadores separados en `scripts\`: `play.ps1` (juego normal: `release`, `--threads 0`, ticks por defecto, sin `--sim-thread`; `-FastMath`, `-Log`, `-Perf` opcionales, y `-Save <ruta>`) y `debug.ps1` (build `dev`, solo para depurar, con aviso claro de que sus tps no valen para medir). Ambos imprimen perfil y banderas al arrancar. Reutilizan `make_shortcut.ps1` si procede. `--fast-math` rompe la bit-exactitud: el lanzador lo anuncia y las mediciones lo declaran (D2).

## 3. Pruebas
- Test sintético: el visor reporta el perfil de build y el modo de ticks en la línea de arranque (hay precedente: «the startup line and the switch line», `host/tests.rs`).
- Medición: serie de tps por ventana de 10 s en una partida de ≥ 30 min con el perfil estándar, coeficiente de variación antes/después.

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Receta estándar + aviso de perfil en el visor; medir si `debug` vs `release` explica la inconsistencia | `fc66fed` |
| 2 | Lanzadores `scripts\play.ps1` y `scripts\debug.ps1` (D4), documentados en `docs/PROFILING.md` y el README | `1079d98` |
| 3 | Registro de tps por ventana en partidas largas; localizar la varianza | `21863b6` |
| 4 | (Alcance rehecho el 2026-12-16 con el informe del usuario) La regla de Minimum FPS recortaba la velocidad por frames lentos que no causaban los ticks: picos a x10/x20 y subida lenta a x80 con ~70 bibites. Corrección y test | `7c7144b` |
| 4b | Coste de `solve`/`narrowphase` en islas grandes y `pool tuner` (lo atribuido en la etapa 3) | `5a644a0` |
| 5 | Cierre y documentación | cierre documental (ver registro) |

## 5. Criterio de cierre
- [x] Tests sintéticos de la sección 3 en verde (línea de arranque con perfil, lanzadores, regla de Minimum FPS, ventanas de `bench`)
- [x] `scripts\check.ps1` exit 0 (2026-12-17, con `CARGO_BUILD_JOBS=4`, `RUST_TEST_THREADS=4`)
- [x] Invariantes de `AGENTS.md` auditadas
- [x] `docs/PARITY_REMAINING.md` y `docs/CHANGELOG.md` actualizados
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Mediciones y registro

### Etapa 1: `debug` frente a `perf` (2026-12-15)
Máquina: 16 hilos lógicos; `--threads 0` (automático, 16 trabajadores); sin otros procesos propios. `rustibites bench` (mundo sintético, semilla fija, `state_fingerprint` idéntico en ambos perfiles: mismo mundo), `--ticks 150 --repeat 3`, dos pasadas alternando binarios. Binarios reconstruidos en esta rama: `dev` = `cargo build -p bibites-cli` (opt-level 1, deps 2), `perf` = `cargo build --profile perf -p bibites-cli` (sin LTO; `release` no se midió: `perf` está a ~10 % de él, regla de `PROFILING.md`).

| Mundo | Perfil | tps por repetición (pasada 1 / pasada 2) | media de tick |
|---|---|---|---|
| 2000 bibites | perf | 313 / 321 (rep 1) | 3.19 / 3.12 ms |
| 2000 bibites | debug | 297 / 277 (rep 1) | 3.36 / 3.62 ms |
| 4000 bibites | perf | 183, 196, 206 / 180, 204, 188 | 4.8–5.3 ms |
| 4000 bibites | debug | 173, 187, 186 / 166, 179, 191 | 5.2–5.6 ms |
| 4000 bibites `--preset rich` | perf | 14, 20, 26 / 35, 52, 31 | 19–49 ms |
| 4000 bibites `--preset rich` | debug | 6, 9, 52 / 17, 51, 68 | 15–113 ms |

Lectura:
- En el **simulador** `debug` pierde ~5–10 % de tps (opt-level 1 en el workspace, 2 en dependencias), no el factor «varias veces» que se suponía. **No explica** la inconsistencia: con mundos sin pellets la dispersión entre repeticiones del mismo binario (±6 %) es parecida a la diferencia entre perfiles.
- Con `--preset rich` la dispersión entre repeticiones del **mismo** binario es enorme (14→26 tps en `perf`, 6→68 en `debug`, p99 de tick 25–300 ms): la inconsistencia aparece sin ventana, sin UI y sin `debug`. Eso apunta a la fuente en el mundo con pellets (SPEC-041/etapa 2), no al perfil.
- No medido: coste de dibujo/UI del **visor** en `debug` (necesita ventana con GPU, no disponible en una sesión automática). El `frames.log` de SPEC-040 trae `join` 27–29 ms por ~1.9 ticks (≈ 14 ms/tick con 4100 bibites y 1480 pellets) y `ui 0.5 ms`, `present 1.8 ms`: nada en esas líneas delata el perfil (el arranque no registraba perfil; la línea `build:` es nueva). Como el simulador pierde ≤ 10 % en `debug`, aunque ese log saliera de `debug`, el `join` (que domina) no se infla de forma relevante; **no se anota advertencia en SPEC-040**.

Etapa 1 cerrada con el commit `fc66fed` (`check.ps1` exit 0).

### Conclusión de la etapa 1
`debug` frente a `release/perf` **no explica** la inconsistencia de tps (≤ ~10 % en el simulador). Se entrega igualmente la receta estándar (`docs/PROFILING.md`, «Standard run») y la línea de arranque `build: ...; ticks: ...` con aviso de `debug`. La varianza (repeticiones de `rich` con 2x–10x entre sí) pasa a la etapa 2.

### Lectura del código (2026-12-15, tras la medición)
`bench --bibites 4000 --preset rich --repeat 1` (perf, 16 hilos): `physics` = 12.9 de 16.9 ms/tick (76 %); dentro, `solve` 24 %, `build-eggs+held` 21 % (2.7 ms con **0 huevos**), `x-order` 12.5 %, `bridge-after` 11 %. El tick completo va de 14 a 23 ms entre repeticiones del mismo binario, casi todo en `physics` (10–18 ms).
- `build-eggs+held` (`crates/bibites-core/src/body/physics_bridge.rs`, lap `PhysBuildEggs` ~l. 1510) no mide solo huevos y agarres: entre `PhysBuildPellets` (l. 1187) y ese lap cae la **promoción de pellets dormidos** (`sleep.promote_overlapping`/`promote_slots`, `close_promoted`, mezcla en orden denso, ~l. 1218-1330). El informe del bench dice 1927 pellets promovidos al paso por tick frente a 93 que se duermen (9349 dormidos / 5127 despiertos de 14 475): la promoción en modo relajado arrastra pilas enteras, así que su coste depende de cuántos pellets toquen a un cuerpo ese tick, que varía con la partida.
- `solve` (islas): 1352 islas con 6006 cuerpos por pasada; el reparto en el pool y el `pool tuner` (inline 26 ms frente a pool 15–17 ms, 5 sondeos) añaden otra fuente de variación entre ticks.
- Candidatas para la etapa 2/3 (sin cambiar nada aún): (a) cuántos pellets se promueven por tick y su coste por fase en una partida larga; (b) si los sondeos del `pool tuner` (ticks inline de 26 ms) producen los picos de tps; (c) `x-order` con 14 000 cuerpos.

### Etapa 2: lanzadores (2026-12-15)
`scripts\play.ps1` (release; `-Perf`, `-FastMath`, `-Log`, `-Save`, `-DryRun`) y `scripts\debug.ps1` (dev, aviso rojo) comparten `scripts\launch_common.ps1`. Comprobados con `-DryRun` y automatizados en `crates/bibites-view/tests/launchers.rs` (6 tests, solo Windows): defecto = `cargo run --release -p bibites-view -- --threads 0`; `-Perf` = `--profile perf`; `-FastMath` añade `--fast-math` y el aviso; `-Log` fija `RUSTIBITES_LOG_FRAMES=1` y redirige stderr a `target\frames-<perfil>-<hora>.log`; `-Save` pasa la ruta (entrecomillada); `debug.ps1` = `cargo run -p bibites-view` con el aviso `DEBUG BUILD`. `make_shortcut.ps1` no cambia (apunta al exe release sin consola). El camino sin `-DryRun` no se ejecutó (abriría la ventana). `check.ps1` exit 0 (commit `1079d98`).

### Etapa 2, corrección: validación de `-Save` y errores de arranque visibles (2026-12-15)
Hallazgo (`-DryRun` no podía verlo): `play.ps1 -Save testdata\real\Default.zip` con la ruta inexistente terminaba con `error: process didn't exit successfully ... (exit code: 1)` sin motivo, porque el visor devuelve 1 (`run_main`) y el exe release es de subsistema Windows (sin consola), así que su `eprintln!` no llegaba a la terminal. Corrección en `launch_common.ps1`: (1) `-Save` inexistente falla antes de compilar con código 2 y un mensaje que nombra la ruta y sugiere abrir sin `-Save`; (2) el lanzador ya no usa `cargo run`: hace `cargo build` (errores de compilación como antes), lanza `target\<perfil>\rustibites-view.exe` con `Start-Process -Wait` y stderr redirigido (al log con `-Log`, o a un temporal), y si el código ≠ 0 imprime las últimas 20 líneas del stderr y propaga el código. La ventana y el flujo normal no cambian. Tests nuevos (3, sin `testdata/` ni ventana; variable de prueba `RUSTIBITES_LAUNCHER_EXE` sustituye el exe): `-Save` inexistente, visor falso que sale con 1 y escribe en stderr, visor falso que sale con 0.

Corrección cerrada: commit `b67a0ba`; `check.ps1` exit 0.

### Etapa 3: registro por ventana y atribución (2026-12-16)
**Instrumentación** (`crates/bibites-cli/src/windows.rs`, `bench --window <N> [--window-csv <ruta>]`): después de cada tick, fuera de su reloj, lee copias de los contadores del mundo (`PhaseTimings`, `SleepStats`, `PoolTunerStats`, `LoadStats`) y por cada ventana de N ticks da tps, ms por tick (media/p95/max), ms por fase y etapa, pellets promovidos/dormidos/despertados por tick, pellets despiertos, cuerpos en islas del solver (y en la isla mayor) y ticks en línea/en pool/de sondeo del `pool tuner` (sondeo = tick que corre por un camino distinto al que el tuner mantiene). Al final de cada repetición: variación (CV) del tps entre ventanas, ventana más lenta frente a la más rápida con las diferencias por fase, y la atribución (correlación de ms/tick con pellets promovidos por tick, dentro de cada ventana y entre ventanas; coste de los sondeos). Tests: `windows::tests` (6, aritmética de ventanas, CV, correlación, atribución, columnas CSV), `engine::tests::window_sampling_does_not_change_the_world` (mismo `state_fingerprint` con y sin muestreo, y los deltas por tick suman lo que dicen los contadores del mundo) y el parseo de `--window`. D3: con `bench --bibites 2000 --preset rich --ticks 300 --threads 0` el `state_fingerprint` es `8161460575717136158` con y sin `--window`.

**Condiciones (D2):** perfil `perf` (sin LTO; `release` no se midió, queda a ~10 %), `--threads 0` (16 hilos lógicos; CPU i7-13620H de portátil, plan de energía «Turbo»), `bench --bibites 4000 --repeat 1` (semilla fija, mismo binario), sin `--fast-math` salvo donde se indica. Había un `rustibites-view.exe` abierto pero inactivo (0.1 s de CPU en 5 s) y la app de Claude trabajando, así que **no era una máquina vacía**. Datos crudos de esta etapa: `target\spec042\*.csv` (no versionados).

| Mundo | Ticks / ventana | Flags | CV del tps entre ventanas | tps ventana más rápida → más lenta | Qué crece en la lenta (ms/tick, frente a la rápida) |
|---|---|---|---|---|---|
| `rich` ×3 (misma semilla) | 3000 / 100 | — | 29.9 / 30.2 / 30.4 % | 63 → 25 (rep 1) | physics +18.8 (solve +10.9, narrowphase +3.6), body +3.1 |
| `rich` | 3000 / 100 | — (con las columnas nuevas) | 32.3 % | 58 → 24 | physics +20.1 (solve +11.1, narrowphase +3.9), body +3.4 |
| `rich` | 3000 / 100 | `--fast-math` | 21.5 % (otra pasada: 34.4 %) | 54 → 26 | physics +15.7 (solve +10.0), body +3.5 |
| `rich` | 12000 / 400 | — | 42.3 % | 60 → 18 | physics +33.5 (solve +22.1) |
| por defecto (sin pellets) ×2 | 3000 / 100 | — | 26.0 / 26.8 / 28.9 % | 216–228 → 86–96 | physics +4.0 (solve +1.8), body +3.0 (pass-b +2.2) |
| por defecto | 12000 / 400 | — | 23.8 % | 253 → 101 | physics +5.2 (solve +3.2) |

Series (rich, 3000 ticks): el tps cae de forma continua de ~58 a ~24 mientras la población se aprieta: cuerpos en islas del solver 6160 → 11 500, isla mayor 225 → 1490 cuerpos, `solve` 3.2 → 14.6 ms/tick. En el mundo por defecto pasa lo mismo a escala menor (islas 270 → 2200 cuerpos, `solve` 0.5 → 2.1 ms). Es **forma del mundo, reproducible**: tres ejecuciones seguidas de 3000 ticks con la misma semilla difieren en la misma ventana un 3.5 % de media (11 % como máximo).

Entre ejecuciones largas de la misma semilla hay además **cambios de nivel de toda la serie** que no vienen del mundo: el mundo por defecto, 12 000 ticks, 4 veces el mismo binario: en la ventana 0, 253 / 184 / 186 / 123 tps (la forma de la curva se repite, el nivel no). Con 2000 ticks y `--threads 0` salen 109 / 141 / 103 tps y con `--threads 6` 122 / 103 / 103. En `rich` de 12 000 ticks el tps pasa de 24 a 60 tps entre dos ventanas (22 → 23) con los mismos cuerpos en islas (9556 → 9432) y todas las fases bajan a la vez (sensing 0.8 → 0.25, solve 17.3 → 5.0, body 3.8 → 2.1 ms): eso no puede venir del solver, parece la máquina (otros procesos, reloj/energía del portátil, núcleos P frente a E).

**Atribución de las hipótesis:**
- **(a) Promoción de pellets dormidos: descartada como causa de la inconsistencia.** Correlación de ms/tick con pellets promovidos por tick, *dentro* de cada ventana (sin la deriva del mundo): −0.08 (`rich`), −0.01 (`--fast-math`), +0.05 (12 000 ticks): nula. Entre ventanas es negativa (−0.7): las promociones son altas al principio (1870/tick, pellets recién colocados) cuando el tick es barato. `build-eggs+held` pesa 1.4–3.3 ms de 17–42 (5–10 %): sube y baja con las promociones, pero no mueve el tps. Podría quitar un par de ms por tick, no explica los 2x.
- **(b) Sondeos del `pool tuner`: real, pero pequeño.** 12–19 sondeos por partida, 14–29 ticks en línea (65–77 ms frente a 37–43 en pool), ~170 ticks de sondeo en `rich` de 3000 ticks (5 %; 750 en el mundo por defecto de 12 000), de los que solo los ticks en línea son caros: ≈ 1 % del tiempo. Son de 8 a 10 de los ~30 ticks más lentos en `rich` (max 91–132 ms) y dan una ventana con p95 alto (p. ej. w26: p95 73 ms frente a ~46), un 5–10 % de tps en esa ventana. Causa los **tirones sueltos**, no la deriva ni el nivel. Observado, **sin confirmar**: en el mundo por defecto de 12 000 ticks el tuner mide al final inline 6.8 ms frente a pool 8.7–10 ms y no cambia (0 cambios): comprobar en la etapa 4 si decide con datos viejos. Y en 3 de 5 ejecuciones largas hay un salto de ≥ 25 % del tps en la ventana de una ronda de sondeos (~tick 9200): coincidencia sin demostrar.
- **(c) `x-order`:** 1.7 → 2.6 ms en `rich` (≈ 7 % del tick, crece lento con el mundo), 0.8 en el mundo por defecto; no es la fuente. En una serie larga (mundo por defecto, 12 000 ticks) bajó 0.63 → 0.12 → 0.94 ms con islas casi iguales (otra vez nivel de máquina; sin confirmar).
- **Lo que sí mueve el tps:** `physics/solve` (≈ 50–65 % de la diferencia entre ventana lenta y rápida), seguido de `narrowphase` y `body/pass-b`: crecen con el tamaño de las islas de contacto (SPEC-041: los cadáveres/cuerpos que se acumulan serán del mismo tipo; aquí no hay cadáveres, 0 en todas las mediciones).
- **`--fast-math`:** misma forma (CV 21–34 %), `x-order`/`build` algo más caros en la primera ventana y sin mejora clara del tps total (30.1–31.2 frente a 30.9–32.2): no cambia el diagnóstico. Las mediciones no son bit-exactas con las otras.
- **Corrección a la etapa 1:** la dispersión de 14–26 tps entre repeticiones de `rich` (y 6–68 en `debug`) **no se reproduce** con la máquina más tranquila (3.5 % entre ejecuciones iguales de 3000 ticks). Probablemente era el nivel de la máquina (sesiones compilando a la vez) más ticks cortos con semillas distintas por repetición; sin confirmar.

### Conclusión de la etapa 3 (en sencillo)
Lo que ves como «tps inconsistentes» son **dos cosas distintas**. La primera es del juego: al principio hay pocos cuerpos pegados y los tps son altos; según se juntan (mundo con muchos pellets, pellets que se apilan alrededor de los bibites), el cálculo de choques (`solve`/`narrowphase`) se come el tiempo y los tps bajan a la mitad o menos de forma continua. Eso se repite igual en cada ejecución con la misma semilla; no es azar ni los pellets dormidos. La segunda es de la máquina: el mismo juego a veces va de golpe un 30–60 % más lento o más rápido durante minutos, con todas las fases a la vez (portátil, otros programas, ahorro de energía), y no se puede arreglar desde el código. Además hay tirones sueltos (un tick de 90–130 ms) que vienen en parte de las pruebas del `pool tuner`. **Etapa 4:** (1) bajar el coste de `solve`/`narrowphase` en islas grandes (donde está el 50–65 % de la caída); (2) afinar el `pool tuner` (menos sondeos en línea cuando el mundo es grande, revisar por qué no cambia en mundos pequeños); la promoción de pellets no necesita arreglo por esto.

Etapa 3 cerrada: instrumentación en `21863b6`; `check.ps1` exit 0 (leído de `$LASTEXITCODE` del propio script). Pendiente para la etapa 4: lo atribuido (solve/narrowphase en islas grandes, `pool tuner`).

### Etapa 4: la regla de Minimum FPS (2026-12-16)
**Informe del usuario:** con unos 70 bibites la velocidad iba a x50–x80, caía de golpe a x10 o x20 y volvía a subir poco a poco.

**Causa (leída en el código):** `TimeController.CheckMinFPS` (`time_keeper::min_fps_scale`) mide los fps cada 0,5 s y, si quedan bajo el mínimo, multiplica la velocidad por `fps / mínimo`. En el juego eso tiene sentido: allí ticks y dibujo van por turnos, así que menos ticks hacen los frames más rápidos. Aquí los ticks de cada frame ya tienen su tope (`room`, `1 / min_fps`). Con la velocidad alta, los frames esperan a los ticks, así que la excepción que ya había (frames que no esperan a los ticks) no saltaba. Un frame lento por otra cosa (un tirón de la máquina, el autosave, la UI) bajaba los fps de ese medio segundo, y la regla recortaba la velocidad en proporción. Después solo la recuperaba poco a poco, cada medio segundo.

**Corrección:** `App::frame_rate_for_governor` suma lo que tardan los ticks en la ventana de medida (`overlap_tick_secs`). Si los ticks de un frame caben en un frame del mínimo, la regla no recorta: el frame lento no lo causan los ticks. Solo se recorta cuando los ticks por sí solos no caben (un tick más largo que el frame mínimo), como en el juego. De paso se quita el ajuste de los fps por el tiempo de UI de SPEC-040 etapa 4, que ya cubre esta regla (y contaba como tiempo serie el dibujo de la UI, que corre a la vez que los ticks); el hueco de los ticks sigue sin descontar la UI construida antes del reparto.

**Test:** `a_stalled_frame_does_not_cut_the_time_scale_when_the_ticks_fit` (máquina modelo, 70 bibites, 4 ms por tick, x20, tirones de 100–500 ms). Sin la corrección: la velocidad cae a x5,39. Con ella: se queda en x20. `an_open_panel_does_not_slow_the_simulation_down` sigue en verde.

### Etapa 4b: islas grandes y `pool tuner` (2026-12-17)
Auditoría del código (sin benchmarks, por petición del usuario). Todo es bit a bit igual que antes: solo cambia el orden en que el pool reparte trabajo independiente y cuándo el `pool tuner` vuelve a medir.

**Islas (`physics/islands.rs`, `physics/solver.rs`):**
- **Coste cuadrático antes del pool.** Por cada soldadura (boca que sujeta) y cada agarre, `ExtraPairs::add` recorría **todos** los pares de contacto de su isla para no repetir el par. En una isla de ~1500 cuerpos con cientos de bocas sobre pellets eran del orden de un millón de comparaciones por tick, en un solo hilo y antes del reparto. Ahora `KnownPairs` guarda solo los pares de los cuerpos de soldaduras y agarres, como lista por cuerpo: cada consulta mira los contactos de un cuerpo. Mismo resultado (la consulta solo decide si el par ya estaba).
- **La isla grande al final.** El pool repartía las islas en tramos consecutivos de igual número de islas. Un tramo con la isla grande (1490 cuerpos frente a ~8 de media) podía empezar el último y era la cola del paso entero. Ahora `island_runs` corta tramos de igual peso (cuerpos + pares) y una isla que pesa un tramo o más va sola; los tramos empiezan del más pesado al más ligero y sus salidas se vuelven a poner en el orden de las islas (cada isla solo escribe sus cuerpos y su salida). En el paso suave (`solve_soft_step`), las islas se ordenan de mayor a menor (cada una escribe solo lo suyo).
- Lo que no se toca: el trabajo **dentro** de una isla (Gauss-Seidel en serie: repartirlo cambiaría el orden de las sumas y rompería la bit-exactitud) y el narrowphase global (ya va por tramos de pares en paralelo y crece con los pares, no con el tamaño de las islas).

**`pool tuner` (`pool_tuner.rs`):**
- **Sondeos en línea repetidos al crecer el mundo.** Cada cambio de tamaño del 41 % ponía a cero la espera de **todos** los modos, así que el modo en línea (el más lento en un mundo grande, y cada sondeo un tirón de 65–77 ms frente a 37–43) volvía a probarse tras cada escalón. Ahora, si el mundo crece solo vuelven a empezar los modos más paralelos; si encoge, los menos paralelos. Los demás conservan su espera.
- **Datos viejos.** El tuner solo volvía a medir si cambiaba el tamaño. Con el mismo número de bibites apiñándose en islas grandes, el tick se encarece al doble y la espera de un modo que perdió puede ser de 8192 ticks. Ahora también vuelve a medir cuando una media lenta del tick (~500 ticks, para que una ráfaga de carga de otro programa no la mueva) se aparta un 41 % de la que tenía al medir. En ese caso no se sabe qué lado favorece (las islas grandes van a un solo hilo cada una), así que empiezan de nuevo todos los modos.
- Al volver a medir se olvidan los tiempos de los otros modos (`PoolTunerStats::arm_ns`). La duda de la etapa 3 («inline 6,8 ms frente a pool 8,7–10 ms y no cambia») era eso: un tiempo de en línea medido cuando el mundo era otro. Las decisiones siempre comparan un sondeo nuevo con la media viva.

**Tests:** `physics::tests::a_big_island_with_welds_on_the_pool_equals_the_serial_step` (pila de 32 × 32 cuerpos con soldaduras entre vecinos que se tocan y que no, más 60 islas pequeñas; pool de 4 hilos frente a serie, bit a bit, con 1 y 10 pasos de solver), `islands::tests` (3: tramos de `island_runs`, `KnownPairs`, `ExtraPairs::add` sin duplicados) y en `pool_tuner::tests`: `a_world_whose_ticks_get_dearer_at_the_same_size_is_measured_again` (con el código anterior el cambio llegaba en el tick 28 128; ahora en el 21 425, cuando paga desde el ~20 900), `a_world_that_grows_on_the_pool_does_not_look_at_inline_again_at_every_step` (sondeos en línea al crecer de 2000 a 8000 bibites: 13 antes, 6 ahora, frente a 7 sin crecer) y `the_times_of_the_ways_measured_for_an_old_world_are_forgotten`. El test de ráfagas de carga (`a_near_tie_under_bursts_of_load_does_not_make_a_world_wander`) obligó a usar la media lenta: con la media rápida cada ráfaga disparaba otra medición y costaba un 13 %.

Etapa 4b cerrada: commit `5a644a0`; `check.ps1` exit 0 (con `CARGO_BUILD_JOBS=4`, `RUST_TEST_THREADS=4`).

### Cierre (2026-12-17)
- **Etapas:** 1 `fc66fed`, 2 `1079d98` (+ `b67a0ba`), 3 `21863b6`, 4 `7c7144b`, 4b `5a644a0`.
- **Qué quedó:** receta estándar y lanzadores (`scripts\play.ps1`, `scripts\debug.ps1`); regla de Minimum FPS corregida; islas grandes y `pool tuner` (4b). La parte del nivel de la máquina (cambios de ritmo de minutos con todas las fases a la vez) no se puede corregir desde el código.
- **No medido:** la ganancia de tps de la etapa 4b (auditoría y tests, sin benchmark, por petición del usuario). El criterio «CV antes/después en ≥ 30 min» de la sección 3 no se cumplió y se da por no exigible aquí.
- Sin cambio de paridad: el `state_fingerprint` no cambió en ninguna etapa de esta spec.
