# SPEC-041 — CorpseTpsAudit

- **Estado:** cerrada (aprobada por el usuario el 2026-12-15; cerrada el 2026-12-16)
- **Rama:** `perf/spec-041-corpse-tps-audit` (desde `develop`)
- **Ítem:** — (reporte del usuario: los cadáveres se comen los tps de la simulación)

## 1. Objetivo y alcance
Auditar y, si la medición lo justifica, corregir el coste de los cadáveres en RUSTibites frente a vanilla.

Referencia en `Here/` (ya leída):
- `BibiteBody.Die` (l.764-814): con `corpsesEnabled` el cuerpo **se queda** en el mundo (collider, rigidbody, joints), sin cerebro, y pasa a `CorpseUpdate` (l.611-618) en cada `FixedUpdate`: gasta `metabolism * corpseDecayFactor * dt` hasta que la salud baja de cero y estalla en carne (`ExplodeToMeat`). Sin `corpsesEnabled` estalla al instante.
- `FieldOfView` (l.107-110): cada bibite vivo recorre a los cadáveres de su rango (`seenCorpses`) además de la lista de bibites.
En Rust: `world/step.rs` (`step_death_resolution`, `explode_corpse`), `world/fov.rs:283` (el cadáver no mira, pero sí es visto), `senses.rs` (`add_corpse`, canal de carne y de bibites), `body/params.rs:1020` (`corpse_tick`), carril `dead` de pass-B en `engine.rs`.

Hipótesis a **medir** (no asumidas):
1. Un cadáver cuesta como un bibite vivo en física/broadphase (cuerpo + colisionadores) pero casi nada en cerebro: su coste está en física y en `sensing` de los demás (cada vivo lo ve dos veces: como bibite y como carne).
2. El tiempo de vida del cadáver (decaimiento por metabolismo × `corpseDecayFactor`) es largo, así que se acumulan en mundos con mucha mortalidad (p. ej. Blood Ocean, Red Death).
3. Rust y vanilla coinciden en comportamiento (por eso son «el mismo coste»); la diferencia, si la hay, está en la constante por cadáver, no en la lógica.

**Fuera de alcance:** cambiar la ecología (vida del cadáver, energía): Faithful no se toca. Solo se aceptan optimizaciones bit-exactas o tras `--fast-math`, y correcciones de paridad con vanilla (etapa 6).

**Cambio de alcance (2026-12-16, usuario):** sin benches ni mediciones; los hallazgos de la auditoría de código se corrigen en tres grupos (etapas 3 a 6). D1 y D2 quedan cubiertos por la etapa 1 y la auditoría.

## 2. Contratos
- **D1 (medir antes de tocar):** la etapa 1 añade un modo de bench con una fracción fija de cadáveres (p. ej. `bench --corpses <n>` o `--preset graveyard`) y la tabla «antes» por fase de `PhaseTimings` con 0 / 25 / 50 % de cadáveres a población total constante.
- **D2:** una corrección solo entra si el cadáver cuesta más de X % del tick por 1000 cadáveres (X fijado en la etapa 1) y la mejora medida ≥ 10 %, como pidió SPEC-023.
- **D3:** hash Faithful idéntico antes/después (serial y multihilo).
- **D4:** si no hay coste anómalo, se cierra sin cambio de código y se documenta (como SPEC-023/029/036).

## 3. Pruebas
- Test sintético: un mundo con N cadáveres da el mismo hash antes/después de cada optimización.
- Test de cuenta: la tabla de `bench` reporta cadáveres vivos por tick (para que la medición no mienta).
- Criterio de rendimiento: `PhaseTimings` antes/después, mismo mundo, perfil `perf`.

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Instrumentación: `bench` con cadáveres + contador por fase; tabla «antes» (0/25/50 %) | `db6ef03` |
| 2 | Diagnóstico: atribuir el coste (física, `sensing`, pass-B, render) y contrastar con vanilla. (Alcance añadido el 2026-12-16 por informe del usuario: los cadáveres contaban en «Number of Bibites» del panel de guardado) | `e99eef4` |
| 3 | Grupo A, bit-exacto (alcance añadido el 2026-12-16 a petición del usuario, sin benches): hallazgos 5 (feromonas una vez por frame), 7 (logros), 6 (imagen del autosave fuera del frame), 9 (tope de tiempo a los sondeos del pool tuner) y 4 (pase extra de sensores sin `HashSet`) | `1da88ec` |
| 4 | Grupo B, bit-exacto: hallazgo 11, pellets que «planean»: fuera del paso mientras solo pierden velocidad, con el mismo movimiento que el paso les da (`physics::coast_free`) | `fee2d0c` |
| 5 | Grupo B, bit-exacto: hallazgo 2, cadáveres quietos fuera del paso, en su sitio (`body/corpse_sleep.rs`) | `655a69d` |
| 6 | Grupo C, cambia el hash: hallazgo 1 (el cadáver pierde el sensor de la boca, paridad con vanilla), 3 (la regla del sueño de pellets cuenta solo los vivos) y 12 (montones de hasta 6 solapes) | `79989ac` |
| 7 | Cierre y documentación | ver `docs/CHANGELOG.md` |

## 5. Criterio de cierre
- [x] Tests sintéticos de la sección 3 en verde
- [x] `scripts\check.ps1` exit 0
- [x] Invariantes de `AGENTS.md` auditadas (módulo nuevo en `body/`; `physics_bridge.rs` sigue bajo 3.500 líneas)
- [x] `docs/CHANGELOG.md` actualizado; `docs/PARITY_REMAINING.md` no tenía ítem de la boca del cadáver
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro de etapas

### Etapa 1 — instrumentación y tabla «antes»
**Rama:** `perf/spec-041-corpse-tps-audit`, creada desde `perf/spec-042-tps-consistency` (no desde `develop`) porque usa `bench --window`, que solo existe allí. **Depende de que SPEC-042 se mergee primero.**

**Paridad verificada** (`Here/`, `BibiteBody.Die` / `CorpseUpdate` / `FieldOfView`): con `corpsesEnabled` el cuerpo sigue en el mundo y gasta `metabolism * corpseDecayFactor * dt` desde energía 0 hasta que la salud baja de 0. En Rust `BibiteBody::die` (`body/params.rs`) y `corpse_tick` lo hacen igual; no se tocó nada de eso.

**Qué se añadió** (`crates/bibites-cli`, solo `bench`):
- `--corpses <N|P%>`: de los `--bibites` totales, cuántos empiezan muertos. Se matan los primeros por id con `World::kill_bibite` y se resuelve con `step_death_resolution` (la ruta real de `Die`; no se fabrican registros). La población total de cuerpos es constante. Determinista con la semilla.
- `--corpse-decay <F>`: `corpseDecayFactor` del mundo sintético (por defecto el del juego, 1). Solo mundo sintético (con `--scenario` es error).
- `--window`/`--window-csv` ahora incluyen la columna `corpses` (cadáveres vivos de media por ventana); además `bench` imprime «corpses: N al inicio, M al final».
- Tests: `synthetic_corpses_come_from_the_death_path_and_keep_the_population` (cuenta de cadáveres, total constante, hash determinista, 0 cadáveres = el mundo de antes, siguen ahí tras 5 ticks) y el parseo en `args.rs`.

**D3 (hash).** `state_fingerprint` idéntico entre el binario anterior (HEAD de SPEC-042 etapa 3) y el nuevo, con 800 bibites, 200 ticks, `default` y `rich`, 1 y 16 hilos, y también con `--window 50`: `10417844811993476969` (default) y `14273989738344161840` (rich). Con `--corpses 25% --corpse-decay 0.01` (800 bibites, 100 ticks) 1 hilo = 16 hilos: `4728008820129804725`. Sin `--corpses` el resto de modos no cambia.

**Condiciones de la medición.** Perfil `perf`, 16 hilos, 4000 bibites en total, 600 ticks, `--window 200`, un seed (el de `bench`), sin `--fast-math`, `--corpse-decay 0.01`. Dos rondas intercaladas (default 0/25/50 → rich 0/25/50, y otra vez); cada celda «r1/r2». Los cadáveres **no se consumen**: 1000/2000 al principio y al final de cada ventana. También con el `corpseDecayFactor` del juego (1) 1000 cadáveres duraron 1800 ticks (60 s de simulación) sin estallar (1001 al final), así que con 600 ticks `0.01` no cambia el resultado; se declara para estabilidad. Máquina con ruido: en `rich` aparecen saltos de nivel entre ejecuciones (ver controles).

**Tabla «antes» — población total 4000, ms por tick (r1/r2):**

| Mundo | Cadáveres | tps | tick media | p95 | máx | sensing | body | physics | solve | isla mayor |
|---|---|---|---|---|---|---|---|---|---|---|
| default | 0 | 231/238 | 4.28/4.16 | 5.91/5.54 | 11.7/7.7 | 0.165/0.159 | 1.56/1.51 | 2.42/2.37 | 0.65/0.64 | 9.9 |
| default | 25 % (1000) | 240/244 | 4.12/4.05 | 5.33/5.41 | 6.9/6.5 | 0.162/0.155 | 1.37/1.35 | 2.45/2.42 | 0.68/0.67 | 7.9 |
| default | 50 % (2000) | 266/270 | 3.71/3.66 | 4.83/4.81 | 7.8/7.8 | 0.137/0.141 | 1.11/1.11 | 2.34/2.28 | 0.64/0.61 | 5.2 |
| rich | 0 | 88/83 | 11.3/12.0 | 13.9/14.6 | 30.1/31.3 | 0.318/0.330 | 1.69/1.85 | 9.05/9.51 | 2.38/2.55 | 232 |
| rich | 25 % (1000) | 87/86 | 11.5/11.6 | 13.6/14.0 | 25.1/26.0 | 0.283/0.276 | 1.56/1.59 | 9.38/9.50 | 2.37/2.45 | 229 |
| rich | 50 % (2000) | 84/88 | 11.8/11.3 | 13.9/13.3 | 21.6/21.5 | 0.236/0.223 | 1.31/1.26 | 10.0/9.60 | 2.27/2.24 | 234 |

Dentro de `body`: `sweep` 0.63→0.56→0.49 y `pass-b` 0.81→0.70→0.54 (default 0/25/50 %); `physics/build-bibites` (0.29-0.30), `x-order` (0.55-0.61) y `solve` casi no cambian: la física **no distingue** entre vivo y cadáver. Los cadáveres ahorran cerebro/sensing/body de los vivos. `rich` está dominado por la física (80-85 %, ~2000-3000 pellets promovidos por tick), por eso el 50 % de cadáveres no lo acelera pero tampoco lo frena.

**Coste marginal (cuánto cuestan 1000 cadáveres de más).** Control: 4000 vivos (A), 4000 vivos + 1000 cadáveres = 5000 cuerpos (B, 2 ejecuciones + 2 repetidas B2), y 5000 vivos (C). Mismo mundo (5000) para B y C: la comparación válida es B contra C. Media por ejecución, ms por tick:

| Mundo | A: 4000 vivos | B: 4000 vivos + 1000 cadáveres | C: 5000 vivos |
|---|---|---|---|
| default | 4.27/4.16 | 4.61/4.49 y 4.89/4.69 | 5.03/5.04 |
| rich | 11.3/11.3 | 15.4/15.3 y 22.0/16.2 | 28.3/16.1 |

Añadir 1000 cadáveres a 4000 vivos sube el tick en `default` ≈ +0.5 ms (≈ +10-12 %); 1000 vivos más subirían ≈ +0.85 ms (≈ +20 %), es decir un cadáver cuesta ≈ la mitad que un vivo. En `rich` las cifras de B y C varían mucho entre ejecuciones (salto de nivel: 28.3 contra 16.1 en C, 22.0 contra 16.2 en B2), pero cada pareja B/C mide lo mismo dentro de la ruido, y el crecimiento sobre A viene sobre todo de que un mundo de 5000 cuerpos también tiene más zonas y pellets (más física): el cadáver no añade nada propio más allá de su cuerpo.

**D2: umbral X.** X = 10 % del tick por cada 1000 cadáveres, medido contra el equivalente en vivos (B frente a C: el cadáver nunca debe costar más que un vivo). Resultado: `default` −7 %; `rich` ≈ 0 % (dentro del ruido). No se supera X: **no hay coste anómalo por cadáver**. (En términos absolutos, 1000 cadáveres sobre 4000 vivos en `default` rondan +10 %, justo el valor de X, pero ese coste es el de ser un cuerpo y es el que paga un vivo y más.)

**Hipótesis para la etapa 2** (sin confirmar): (1) el coste de un cadáver es el de su cuerpo en `physics` (build-bibites, x-order, solve), sin extras; (2) falta contrastar `sensing` con cadáveres vistos (pocos bibites ven mucho) y el carril `dead` de pass-b en mundos con muchos cuerpos en contacto; (3) la caída de tps de SPEC-042 se explica por islas de contacto; falta comprobar cuántos cadáveres tenían esas ejecuciones (ahora la columna `corpses` de `--window` lo dice).

**Conclusión (en sencillo).** Los cadáveres no se comen los tps de forma desproporcionada: cada uno cuesta como un cuerpo cualquiera y menos que un bibite vivo, porque no piensa ni mira. En el mundo normal, cada 1000 cadáveres añadidos suman ≈ 0,5 ms por tick (≈ 10 %); un bibite vivo cuesta casi el doble. En el mundo rico la física domina y los cadáveres casi no cambian nada. Lo que sí hay que vigilar es que acumular muchos cuerpos aumenta la física, igual que en el juego original. Falta la etapa 2 para confirmarlo por fase y contra vanilla.

### Etapa 2 — diagnóstico y conteo del panel de guardado (2026-12-16)
**Conteo (informe del usuario):** el panel de guardado mostraba en «Number of Bibites» `world.bibites.len() + eggs`, que incluye los cadáveres. En vanilla, `SaveGamePanel.cs:52` muestra `BibiteTracker.bibites.Count + eggs.Count`, y `Die()` saca al bibite del tracker (`BibiteTracker.BibiteDeath`). Corregido en `panels/save_panel.rs`: cuenta solo los vivos más los huevos (el `nBibites` del archivo ya los excluía). Test: `the_save_panel_does_not_count_corpses_as_bibites`.

**Coste (leído en el código):**
- El turno del cadáver ya es ligero: en pass-B solo `corpse_tick` (salud y energía), sin cerebro ni órganos. No pide agarre (`grab_slots = 0`), no mira (`fov.rs:283`) y su cuerpo se actualiza por la ruta rápida de 64 bytes.
- **La diferencia con vanilla está en la física.** El cadáver sigue siendo un cuerpo completo del paso (broadphase, narrowphase, islas, solver) en cada tick. Unity/Box2D **duerme** los cuerpos quietos: un cadáver en reposo no cuesta nada hasta que algo lo toca. El motor de RUSTibites no modela el sueño (`physics/mod.rs`, «Sleeping … not modelled»), y los cadáveres apilados con pellets forman islas de contacto grandes; es el `solve`/`narrowphase` que crece (SPEC-042 etapa 3).
- Además, el interruptor que duerme los pellets en reposo compara con `dense.len()`, que incluye a los cadáveres. Con muchos cadáveres puede apagarse aunque los pellets sean muchos.

**Etapa 3 (corrección):** sacar del paso a los cadáveres en reposo exacto (velocidad cero, sin fuerzas, sin contacto), como ya se hace con los pellets (`pellet_sleep`), de forma bit-exacta: un cuerpo así no cambia al pasar por el paso. Medición antes/después con `bench --corpses`.

### Auditoría de código de fugas de tps (2026-12-16, sin tests ni benches)
Hecha leyendo el código, a petición del usuario. Cada hallazgo dice dónde está, qué cuesta y si cambia la partida. **Nada de esto está corregido todavía.**

#### A. Cadáveres
1. **El cadáver conserva el sensor de la boca** (bug, no pasa en vanilla). Vanilla, `BibiteMouth.OnDeathStatusChange`: `mouthTrigger.enabled = alive` y `nInMouth = 0`. Rust: el tercer collider de `BibiteRecord::refresh_colliders` (`body/store.rs`) es el sensor de la boca, y nada lo quita al morir.
   - **Coste:** cada tick, cada cadáver busca solapes de su boca con pellets y bibites, genera eventos de trigger, llena `mouth_targets` y los poda (`physics_bridge.rs`, `after_step`).
   - **Partida:** un par boca-boca (`physics_bridge.rs` l.218) mete al cadáver como objetivo de la boca de un vivo aunque los cuerpos no se toquen. En vanilla, no.
   - **Arreglo:** pequeño. Sin sensor de boca en el cadáver; vaciar `mouth_targets` al morir. Cambia el hash Faithful de partidas con cadáveres (corrección de paridad).
2. **Los cadáveres nunca duermen en la física** (diferencia de motor). Unity/Box2D duerme los cuerpos quietos; `physics/mod.rs` no modela el sueño. Cada cadáver hace el paso completo en cada tick: build, caja, orden x, sweep, integración, write-back. Los que se tocan con pellets u otros cadáveres forman islas que se resuelven en cada tick (`solve`/`narrowphase`).
   - **Coste:** medido en la etapa 1, un cadáver ≈ la mitad que un vivo. Con 70 vivos, unos cientos de cadáveres pesan tanto como todos los vivos.
   - **Arreglo:** grande. Sacar del paso a los cadáveres en reposo exacto, como `pellet_sleep.rs` con los pellets. Ojo: los cuerpos de bibites usan arrays persistentes en orden denso (`physics_bridge.rs` l.940-1060: `bodies`, gens, coms, boxes, solver, ids), así que no basta con copiar la capa de pellets.
3. **Los cadáveres pueden apagar el sueño de los pellets** (menor). La regla de `physics_bridge.rs` (l.1086-1100) exige `pellets × 4 ≥ dense.len()` para empezar y `× 8` para seguir, y `dense` incluye a los cadáveres. Con muchos cadáveres y pocos pellets, todos los pellets vuelven al paso. **Arreglo:** pequeño, contar solo los cuerpos vivos.
4. **La boca del vivo junto a montones de cadáveres** (condicional). Cuando el broadphase denso llega a su tope (`dense_cap_hit`), corre `append_sensor_triggers` (`physics/broadphase.rs` l.1059). Ese pase recorre todos los cuerpos y colliders, monta una rejilla y usa un `HashSet` en ese tick. Los montones de cadáveres y pellets son justo lo que lo dispara.

#### B. Visor: trabajo serie que le quita hueco a los ticks
Todo lo que el frame hace antes de `dispatch_overlapped_ticks` se descuenta del hueco de los ticks (`room = 1/min_fps − before`).
5. **Partículas de feromonas dos veces por frame.** `phero_particles::advance` se llama en `App::advance` (`sim_editors.rs`) y otra vez en `build_scene` (`render/mod.rs`). La segunda tiene `dt = 0`, pero igual recorre todas las manchas de feromona, recoge sus ids en un `Vec` y monta un `HashSet` nuevo (`render/phero_particles.rs`, `advance_field`). No se limita a la cámara. Con miles de manchas es trabajo serie de cada frame, repetido. **Arreglo:** pequeño, un solo pase por frame y sin crear el `Vec`/`HashSet` cada vez.
6. **Autosave en el hilo de la ventana.** `tools_hud.rs` (l.1608-1620): `world.to_contents()` (copia de todo el mundo) y `save_picture()` (la imagen) corren en el hilo de la ventana; solo la compresión va a otro hilo. Cada autosave es un frame largo, y con la regla de Minimum FPS de antes era un recorte de velocidad (eso ya está corregido en SPEC-042 etapa 4). **Arreglo:** mediano, hacer la imagen y la copia fuera del frame o repartidas.
7. **Escaneo de logros cada segundo** (`achievements_frame`, `sim_editors.rs` l.3194-3215). Recorre todos los registros de 2,3 KB (cadáveres incluidos, que salta uno a uno) cada segundo, aunque los dos logros ya estén desbloqueados. **Arreglo:** pequeño, dejar de escanear cuando ya están y saltar el escaneo si no hay nada que ganar.

#### C. Física y pool (de SPEC-042 etapa 3, aún abiertos)
8. **`solve`/`narrowphase` crecen con las islas de contacto** (50-65 % de la caída entre ventanas lentas y rápidas). Se suma al punto 2: los cadáveres y pellets apilados agrandan las islas.
9. **Sondeos del `pool tuner`** en partidas largas: 14-29 ticks en línea de 65-77 ms (tirones sueltos). Queda por ver si decide con datos viejos en mundos pequeños.
10. **Solver de islas en cuanto un bibite quiere agarrar** (por confirmar). `physics/mod.rs` l.2180: `island_mode = fine_steps > 1 || welds || any_grab`. Basta que un solo bibite tenga `desire_grab ≥ 0.15` para que todo el paso vaya por el solver de islas en lugar del plano. Falta leer si ese camino cuesta más con muchos cuerpos.

#### D. Pellets en la física (auditoría del 2026-12-16)
Vanilla: cada pellet es un `Rigidbody2D` con los valores por defecto de Unity, y Box2D lo **duerme** cuando su velocidad lineal baja de 0,01 u/s y la angular de 2°/s durante 0,5 s (`linearSleepTolerance`, `angularSleepTolerance`, `timeToSleep`; `Here/` no los cambia). Rust: `pellet_sleep.rs` solo duerme un pellet cuyo paso es la identidad bit a bit.

11. **Un pellet empujado tarda cientos o miles de ticks en volver a dormirse** (la fuga principal de los pellets). `physics_bridge.rs` l.1779-1792: duerme solo si `pos`, `velocity` y `angular_velocity` no cambiaron **ni un bit** (la rotación tolera `REST_ROTATION_NOISE` en modo relajado). Pero el arrastre (`solver.rs` l.472-476: `v *= 1 / (1 + h·c)`) reduce la velocidad un poco cada tick, y los bits siguen cambiando hasta bajar a los subnormales (~1e-43).
   - **Cuentas** con drag 5 (el valor de `BodySettings`), 30 ticks/s, plantas de densidad 0,015:
     - Pellet de 20 de cantidad (`c ≈ 16,7`, factor 0,64 por tick): ~220 ticks (≈ 7 s) en dormirse. Vanilla: ~25 ticks.
     - Pellet de 400 (`c ≈ 3,7`, factor 0,89): ~850 ticks (≈ 28 s).
     - Giro (`angular_damping = drag / 2 = 2,5`, factor 0,92): **~1200 ticks (≈ 40 s)** para cualquier pellet que gire, aunque esté quieto a simple vista.
   - **Efecto:** cada toque de un bibite, cada pellet nuevo que cae junto a otro y cada mordisco deja a ese pellet (y a lo que toque) en el paso completo durante decenas de segundos. Mientras está despierto pasa por build, caja, orden x, sweep, narrowphase y solver, y cada cuerpo del paso pregunta además a la rejilla de durmientes.
   - **Arreglo:** decisión del dueño (cambia el hash Faithful). Opción a: umbral de reposo como Box2D (velocidad < tolerancia durante 0,5 s y entonces se pone a cero); es más fiel a vanilla, pero cambia la partida. Opción b: bit-exacta, sin cambiar la partida; hay que estudiar si se puede predecir el punto fijo de `v·k` sin simularlo.
12. **Los montones de pellets no se duermen nunca.** `pellet_sleep.rs` (`settle`): en modo exacto, un pellet no duerme si su caja toca la de otro durmiente. En modo relajado (el de por defecto) puede tocar hasta `MAX_OVERLAPS = 3`, y un durmiente con 3 ya no admite más. En una zona densa de plantas, o en el montón de carne de un cadáver que estalla (`spawn_meat_pile`), los pellets que tocan a 4 o más se quedan despiertos para siempre, con todos sus contactos resueltos en cada tick. Box2D duerme la isla entera cuando toda está quieta. Es la fuente probable del `solve`/`narrowphase` que crece (SPEC-042 etapa 3).
13. **Tocar un pellet de un montón dormido mete el montón entero en el paso.** `close_promoted` es transitivo: en modo relajado, si un bibite toca un pellet, entran todos los que se solapan con él, y en cadena. Es correcto (así el resultado es el mismo), pero cada bibite que pasta en una zona densa mete grupos enteros en cada tick.
14. **Red Death despierta a todos los pellets de su zona en cada tick.** `world/step.rs` l.695: el daño de la plaga hace `change_amount` en cada pellet dentro del radio, en cada tick. Cambiar la cantidad marca el pellet como sucio (`mark_dirty`) y lo despierta. Solo pasa durante el evento.
15. **El sueño se apaga por proporción, no por coste** (ver A3). Con pocos pellets frente a los cuerpos (cadáveres incluidos), la capa entera se desactiva y todos los pellets vuelven al paso.

#### Revisado, sin fuga
- El turno del cadáver en pass-B es solo `corpse_tick`, sin cerebro ni órganos, y su cuerpo va por la ruta rápida de 64 bytes.
- La visión de los vivos ve al cadáver como bibite y como carne, igual que `FieldOfView` de vanilla. El cadáver no mira.
- El hash espacial actualiza a cada bibite en cada tick de sensing, pero tiene un camino corto si no cambia de celda (`world/spatial.rs`, `update`).
- La masa y el arrastre del cadáver no cambian (`corpse_tick` no toca geometría ni órganos); vanilla tampoco llama a `UpdateDrag` en el cadáver.
- El cadáver suelta lo que tenía agarrado al morir (`let_go_on_death`).
- `HudInfo::collect` (cada 0,2 s) usa resúmenes de coste constante.
- El paso de física es 1 por tick con 5 + 3 iteraciones, como Box2D por defecto.

#### Orden propuesto
1, 3, 5 y 7 (pequeños) → 11 y 12 (pellets: el mayor coste de física; necesitan decidir entre fidelidad a Box2D o bit-exactitud) → 6 → 2 (cadáveres dormidos, que se resuelve con la misma decisión que 11-12) → 8-10 (con SPEC-042 etapa 4b).

### Etapas 3, 4 y 6 — correcciones de la auditoría (2026-12-16, sin benches)
Por petición del usuario se aplicaron los hallazgos en tres grupos, sin medir antes/después (la ganancia es trabajo que deja de hacerse).

**Etapa 3, grupo A (bit-exacto, nada toca la simulación):**
- 5: `phero_particles::advance` sale enseguida en la segunda llamada del frame (mismo reloj, mismas manchas) y ya no crea `Vec` ni `HashSet` por llamada.
- 7: el escaneo de logros de cada segundo no recorre los registros si los dos logros ya están desbloqueados (Einstein se sigue leyendo, porque vacía un contador).
- 6: el autosave construye la escena en el frame, pero el dibujo por software y el PNG van al hilo del autosave (`world_screenshot_job`; los atlas pasan a `Arc`).
- 9: un sondeo del pool tuner termina cuando ha costado 0,4 s más que el titular (o 4 ticks del titular en mundos pesados). Antes, una vía seis veces más lenta corría 7 ticks seguidos. Test `a_probe_of_a_way_several_times_slower_ends_within_its_budget`, que falla sin el cambio. No se ha demostrado que esta sea la causa de los tirones de SPEC-042: es un tope.
- 4: el pase extra de sensores usa un `Vec` ordenado y reutilizado en lugar de un `HashSet` nuevo.

**Etapa 4, grupo B, pellets (bit-exacto):** en lugar de la «deuda» que se paga al despertar, el pellet **planea**:
- **Cuándo planea:** un pellet que no está agarrado y cuya posición y rotación no cambiaron al bit en su paso (aunque cambie su velocidad) se duerme como planeador.
- **Dónde vive:** está en la rejilla de durmientes, y cualquier cuerpo cuya caja lo toque lo promueve al paso.
- **Qué recibe cada tick que no entra:** `physics::coast_free`, que es la misma copia (`mirror_body`), la misma forma cerrada (`integrate_free`) y el mismo write-back que el paso da a un cuerpo sin pares. Por eso el resultado es idéntico por construcción.
- **Solapes:** un planeador no solapa a ningún otro durmiente, y nadie se duerme encima de él (su grado queda lleno).
- **Cuándo termina:** cuando su velocidad deja de cambiar pasa a ser un durmiente normal.
- **Cambios de dt o drag:** están en el sello de la rejilla, así que si cambian, todo despierta.
- **Fallo encontrado y corregido durante la etapa:** un planeador que despertaba y volvía a planear en el mismo tick quedaba dos veces en la lista y recibía dos planeos.
- **Tests:**
  - `coasting_pellets_leave_the_world_as_the_layer_without_coasting` compara byte a byte en modo exacto y relajado, con 1 y 8 hilos, y patadas, giros, cambios de cantidad y borrados.
  - Los tests de capa exacta frente a sin capa siguen idénticos, ahora con planeo.

**Etapa 6, grupo C (determinista, cambia el hash):**
- 1, paridad (`BibiteMouth.OnDeathStatusChange`):
  - Al morir, por cualquiera de los dos caminos (`resolve_death` y `die_now`), `mouth_off_on_death` vacía la boca y da al registro una generación de colliders nueva.
  - `build_bibite_physics_body` no añade el sensor si el cuerpo está muerto.
  - `revive` devuelve la boca.
  - Test `a_corpse_has_no_mouth_trigger_and_a_revived_bibite_gets_it_back`.
- 3: la regla que enciende la capa de pellets dormidos resta los cadáveres, que se cuentan en el build sin leer registros. Test `corpses_do_not_turn_the_resting_pellet_layer_off`, que falla sin el cambio.
- 12: `MAX_OVERLAPS` pasa de 3 a 6, así que el interior de un montón hexagonal ya duerme (modo relajado; solo cambia la rotación guardada de pellets quietos).

### Etapa 5 — cadáveres quietos fuera del paso (2026-12-16, bit-exacto)
Un cadáver quieto se construía, se encajaba, se ordenaba y se barría en el broadphase, se integraba y se escribía de vuelta cada tick, como un bibite vivo. Ahora **duerme en su sitio** (`body/corpse_sleep.rs`):
- **Cuándo se duerme:** al final de un paso en el que se cumplen todas estas condiciones:
  - el paso no cambió su pose al bit;
  - no tuvo contactos ni nada en la boca;
  - no sujeta nada;
  - el movimiento libre del paso (`physics::free_motion`, la forma cerrada que reciben los cuerpos sin pares) devolvería esa misma pose;
  - su caja no solapa a otro cadáver dormido ni a un pellet dormido.
- **Cómo queda fuera del paso:** conserva su posición densa, porque los cuerpos, las cajas, las copias del solver y las filas del barrido van por posición densa. Durante el paso queda inactivo y con caja inválida; después del paso se reactiva, y el barrido posterior no toca su registro.
- **Qué lo despierta:**
  - un cambio en su clave: las 14 palabras de la pose de 64 bytes que lee el movimiento libre (pose, fuerza, masa, inercia, damping y generación de colliders) y sus flags;
  - una escritura en su registro fuera de su turno;
  - la caja de cualquier cuerpo del paso que lo solape;
  - una unión que lo nombre (soldado o agarre soltado);
  - un cambio del paso de tiempo o del tamaño del mundo.
- **Por qué es exacto:** el paso que se salta habría devuelto la misma pose.
- **Fallo latente corregido en el broadphase:** el orden en x que se arrastra entre ticks solo se rehacía si cambiaba el número de cajas. Un cuerpo que volvía al paso con el mismo total podía quedar fuera del orden. Ahora también se rehace si cambia qué cajas son válidas. El orden es total, así que el resultado no cambia.
- **Test:** `resting_corpses_leave_the_world_as_it_would_be_without_the_layer` compara el mundo byte a byte con y sin capa, con 1 y 8 hilos, mientras los vivos se mueven entre los cadáveres y estos son empujados, movidos, girados y aparecen muertes nuevas. En 240 ticks se saltaron 11.116 pasos de cadáver.
  - Falla si se quita el despertar por solape (salta la aserción interna) o la condición de reposo (diferencia de bytes).
  - Los 775 tests del núcleo pasan con la capa siempre activa; sus aserciones comparan cada paso con la referencia serie.
