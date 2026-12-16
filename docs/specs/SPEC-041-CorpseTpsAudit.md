# SPEC-041 — CorpseTpsAudit

- **Estado:** en curso (aprobada por el usuario el 2026-12-15; etapa 1 hecha)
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

**Fuera de alcance:** cambiar la ecología (vida del cadáver, energía): Faithful no se toca. Solo se aceptan optimizaciones bit-exactas o tras `--fast-math`.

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
| 2 | Diagnóstico: atribuir el coste (física, `sensing`, pass-B, render) y contrastar con vanilla. (Alcance añadido el 2026-12-16 por informe del usuario: los cadáveres contaban en «Number of Bibites» del panel de guardado) | ver registro |
| 3 | Corrección (si D2 lo permite) | — |
| 4 | Medición «después», cierre y documentación | — |

## 5. Criterio de cierre
- [ ] Tests sintéticos de la sección 3 en verde
- [ ] `scripts\check.ps1` exit 0
- [ ] Invariantes de `AGENTS.md` auditadas
- [ ] `docs/PARITY_REMAINING.md` y `docs/CHANGELOG.md` actualizados
- [ ] Estado `cerrada` y foco rotado en `docs/specs/README.md`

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

