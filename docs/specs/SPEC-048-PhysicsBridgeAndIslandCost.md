# SPEC-048 — PhysicsBridgeAndIslandCost

- **Estado:** cerrada (sin cambio de código que cumpla D2: etapas 1 y 2 cierran con la medición, como `SPEC-029`)
- **Rama:** `perf/spec-048-physics-bridge-island-cost`
- **Ítem:** — (petición del usuario: dónde optimizar; medición sobre sus partidas)

## 1. Objetivo y alcance

Bajar el coste por tick de la fase `physics` en modo Faithful, sin cambiar un bit del resultado. La física es la fase dominante en las dos
partidas medidas del usuario (2026-12-17, `target\release\rustibites.exe bench --scenario <save> --ticks 300 --repeat 3`, 16 hilos, binario
de `fix/spec-047-follow-tps-saver-refresh`):

| Partida | Bibites (vivos) | ticks/s | `physics` | `solve` | `build-bibites` + `build-eggs+held` | `bridge-after` |
|---|---|---|---|---|---|---|
| Drifting Scenario | 633 (192) | 674 (615–758) | 48–49 % | 0,15–0,16 ms | 0,18–0,24 ms | 0,10–0,16 ms |
| Drifting Murfus | 1890 (1703) | 86 (85–88, ±1,9 %) | 52–59 % | 2,09–2,14 ms | 1,44–1,87 ms | 0,61–0,65 ms |

Nota (2026-12-17, auditoría de `SPEC-049`): la fila de Murfus se midió con la máquina cargada por otro proceso. Sin carga, el
mismo comando da 204–218 ticks/s (±3,6 %) con `physics` al 57–61 %; a 1 hilo, 235 ticks/s. Los repartos entre etapas se mantienen; los ms
absolutos de la tabla son unas 2,5 veces los reales. Las mediciones de antes/después de esta spec se toman con la máquina sin carga.

Evidencia añadida (2026-12-17, auditoría de `SPEC-050`, Murfus, 300 ticks, ejecuciones intercaladas con la misma carga de fondo): con
todo el tick en el pool (`RUSTIBITES_GATES=fixed`, 16 y 6 hilos) `solve` cuesta 1,30 ms frente a 1,35–1,40 en línea, aunque las ~455 islas
sí se reparten (`held >= island_bodies` y más de `2·ISLANDS_PER_CHUNK` islas: `fine_steps`, l. ~556). Si repartir las islas apenas baja la
etapa, casi todo su tiempo está fuera de `run_island`: la preparación de las piezas y el volcado posterior, en serie. Eso refuerza la
hipótesis de la etapa 2. `build-eggs+held` sale más cara en el pool (0,52 ms frente a 0,40): la etapa 1 mira también su reparto.

En las dos, el traspaso de datos entre el mundo y el motor de física cuesta lo mismo que resolver los choques (`solve`). Islas pequeñas en
las dos (la mayor, 4–5 cuerpos; ~455 islas por paso en Murfus): no es el caso de los mundos amontonados de `SPEC-026`.

Dos frentes, una etapa cada uno:

- **Traspaso** (`crates/bibites-core/src/body/physics_bridge.rs`): `Stage::PhysBuild` (l. ~1203), `Stage::PhysBuildEggs` (l. ~1679,
  huevos, soldaduras de lo que sostiene cada bibite, cadáveres dormidos que entran en el paso) y `Stage::PhysBridge` (l. ~2236, contabilidad
  de contactos, poses, daño de colisión, sueño de pellets y cadáveres).
- **Islas** (`crates/bibites-core/src/physics/islands.rs`, `fine_steps` / `run_island`): los 10 pasos finos por tick de cada isla con
  contactos rehechos en cada paso. El `solve` mide casi lo mismo en ticks en línea (rep. 1, 2,09 ms) que en el pool (rep. 2-3, 2,13 ms):
  hipótesis a confirmar en la etapa 2, un coste fijo por isla y por paso (preparación, `IslandScratch`, reparto) que no se reparte bien.

**Fuera de alcance:** cualquier cambio del orden de las operaciones de coma flotante del solver (coloreado de restricciones, solver
paralelo dentro de una isla, warm starting distinto): eso cambia el resultado y solo cabría detrás de `--fast-math`, en otra spec. Tampoco
la fase `body` ni `sensing`, ni la detección de pares (`broadphase`, `x-order`), salvo lo que el traspaso toque de paso.

## 2. Contratos

- **D1 (paridad):** el `state_fingerprint` de `bench --json` es idéntico antes y después, en serie (`--threads 1`) y con pool
  (`--threads 0`), en los mundos de referencia de §3. Un cambio que lo mueva se descarta, no se aproxima.
- **D2 (umbral de ganancia, regla de `SPEC-023`):** un cambio se queda solo con al menos un 10 % de ganancia medida en la etapa de
  `PhaseTimings` que toca y no más de un 3 % de pérdida en el total de cualquier mundo de referencia. Si nada lo cumple, la etapa se cierra
  sin cambio de código y lo anota (como `SPEC-029`).
- **D3 (dónde medir):** cada etapa añade primero los `Stage` anidados que le hagan falta para partir su coste (por ejemplo huevos /
  soldaduras / cadáveres dentro de `build-eggs+held`; preparación / pasos finos / volcado dentro de `solve`) y los mantiene: son parte del
  diagnóstico de `bench`. Coste de los temporizadores despreciable frente a lo medido (mismo mecanismo `clock.lap`).
- **D4 (candidatos, no promesas):** a confirmar con los temporizadores de D3 antes de tocar nada.
  - Traspaso: evitar el `Vec` nuevo por tick de `holders_now` y de las partes del pool (reutilizar buffers del `scratch`); no reconstruir
    el cuerpo de un huevo que no cambió (`build_egg_physics_body` se llama para todos cada tick); aumentar la tasa de la vía rápida por pose
    de `build-bibites` (contar cuántos caen a `update_bibite_physics_body` y por qué).
  - Islas: reutilizar el `IslandScratch` por trabajador en lugar de por isla; agrupar islas pequeñas en tandas mayores
    (`ISLANDS_PER_CHUNK`, `island_runs`) según lo que mida D3; evitar recalcular poses y contactos de una isla que no se movió en un paso fino
    solo si el resultado es bit a bit el mismo.
- **D5:** sin archivos nuevos en la raíz de `src/`; si `physics_bridge.rs` (2478 LOC) o `islands.rs` (1370 LOC) crecen, el límite de ~3500
  LOC de producción sigue mandando.

## 3. Pruebas

- **Paridad (sintético):** test que corre un mundo sintético con huevos, bibites que sostienen pellets y cadáveres dormidos N ticks en serie
  y con pool, y compara el `state_fingerprint` con el valor fijado antes del cambio. Los tests existentes de `physics/tests.rs` y del puente
  (incluida la aserción `#[cfg(test)]` de cuerpo reconstruido = cuerpo conservado) siguen en verde.
- **Temporizadores (sintético):** test de que los `Stage` nuevos aparecen en `PhaseTimings` y suman como mucho la etapa que parten.
- **Rendimiento (protocolo de `PROFILING.md`, `SPEC-023`):** binario `perf` antes y después, 5 ejecuciones alternas de cada uno, a 1 hilo y
  automático, mediana y rango en ticks/s y en ms de cada etapa tocada:

  ```powershell
  target\perf\rustibites.exe bench --bibites 2000 --pellets 10000 --ticks 300 --repeat 1 --json
  ```

  ```powershell
  target\perf\rustibites.exe bench --bibites 5000 --pellets 10000 --ticks 200 --repeat 1 --json
  ```

  Verificación local opcional, no requisito de cierre (no se commitea): las dos partidas del usuario de §1 con `--scenario`.

## 4. Etapas

| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Traspaso: temporizadores anidados en `build-eggs+held` (`held/egg-bodies`, `held/promote`, `held/welds`) y `bridge-after` (`after/bibites`, `after/pellets`, `after/eggs`, `after/contacts`); candidatos de D4 medidos: ninguno pasa D2 | `708ceac` |
| 2 | Islas: temporizadores anidados en `solve` (`solve/setup`, `solve/islands`, `solve/merge`); hipótesis del coste fijo por isla confirmada a medias (§7); candidato de D4 medido: no pasa D2 | `97ff161` |
| 3 | Cierre: resultados en §7, `PROFILING.md` (hotspots), índice y changelog | este commit |

## 5. Criterio de cierre

- [x] Tests sintéticos de la sección 3 en verde
- [x] `state_fingerprint` idéntico antes/después en serie y con pool (D1)
- [x] Ganancia medida que cumple D2 en cada cambio que se queda (o etapa cerrada sin cambio, anotado): no queda ningún cambio de comportamiento; solo los temporizadores
- [x] `scripts\check.ps1` exit 0
- [x] Invariantes de `AGENTS.md` auditadas
- [x] `docs/PROFILING.md` y `docs/CHANGELOG.md` actualizados
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro

- 2026-12-17: borrador a partir de las mediciones de §1.
- 2026-12-18: etapas 1 y 2 (`708ceac`, `97ff161`): temporizadores anidados (`Stage::parent`, 10 etapas nuevas, `STAGE_COUNT` 34) y tests. Candidatos de D4 probados y descartados (§7). Etapa 3: cierre.

## 7. Resultados

Máquina sin carga explícita pero con navegador abierto: el multihilo de Murfus oscila ±20 % entre ejecuciones (rango 66–218 ticks/s en una tanda), así que las cifras de decisión son las **de 1 hilo** (±2 %); `bench --threads 1`, `perf`, 5 ejecuciones alternas, mediana. «Antes» = binario de `develop` (`d9b7df7`); «después» = esta rama (solo temporizadores).

| Mundo (1 hilo) | ticks/s antes → después | `physics` ms antes → después |
|---|---|---|
| sintético 2000 + 10000 pellets, 300 ticks | 197,1 → 208,8 | 2,658 → 2,516 |
| sintético 5000 + 10000 pellets, 200 ticks | 117,4 → 118,1 | 4,159 → 4,110 |
| Drifting Murfus (local, opcional), 300 ticks | 217,4 → 220,3 | 2,236 → 2,204 |

Las diferencias están dentro del ruido: los temporizadores nuevos (≈10 `Instant` por tick) no cuestan nada medible (D3). `state_fingerprint` idéntico en las seis combinaciones mundo × (1 hilo, automático): `6891728745730899043`, `4506715381631885385` y, en Murfus, `16170993843890944952` (300 ticks).

**Reparto medido con los temporizadores nuevos (Murfus, 1 hilo, ms/tick):**

- `solve` 0,85: `solve/setup` 0,16 (islas, empaquetado de cuerpos, pares, soldaduras) · `solve/islands` 0,49-0,51 · `solve/merge` 0,06; el resto (~0,11) es la preparación previa a `fine_steps`. 453 islas por pasada con 895 cuerpos (la mayor, 5): ~1,1 µs por isla.
- `build-eggs+held` 0,25: `held/promote` 0,14 · `held/welds` 0,09 · `held/egg-bodies` ≈ 0 (Murfus no tiene huevos; en los sintéticos tampoco).
- `bridge-after` 0,19: `after/bibites` 0,15 · `after/pellets` 0,03 · `after/eggs` ≈ 0 · `after/contacts` 0,04-0,09.
- En los sintéticos de §3 `build-eggs+held` es casi todo `held/promote` (0,37-0,47 ms: la capa de pellets dormidos preguntando por cada cuerpo) y `solve` no entra en modo isla (un paso fino por tick y sin agarres: `solve/*` = 0).

**Hipótesis de la etapa 2 (coste fijo por isla en el pool): confirmada a medias.** `solve/islands` vale 0,48-0,50 con 1, 6 y 16 hilos (el reparto de islas no se activa por debajo de `island_bodies`) y sube a 0,64-0,68 con `RUSTIBITES_GATES=fixed` (pool forzado): cada isla cuesta ~1 µs de trabajo, menos que lo que cuesta repartirla; no hay ganancia posible repartiendo más fino y el límite es el reparto, que es de `SPEC-050`. `solve/setup` (0,16-0,19) es el único coste fijo que queda y no se debe a asignaciones.

**Candidatos de D4 medidos (ninguno pasa D2):**

1. *Búsqueda binaria por posición densa en lugar de la tabla `pellet_body_offset`* (quita el relleno de la tabla por tick): `build-eggs+held` 0,223 → 0,234 (+5 %, a 1 hilo, 3 ejecuciones alternas): sin ganancia. Revertido.
2. *Reutilizar `local` y `local_bodies` de `fine_steps` entre ticks (sin asignar por tick):* `solve/setup` 0,155 → 0,150 (-3 %, bajo D2): el coste es de trabajo (recorridos y copias de 895 cuerpos, ~190 ns por cuerpo), no de asignación. Revertido. Bajarlo de verdad exigiría que `run_island` trabaje sobre índices en lugar de copias de `PhysicsBody` (224 bytes): cambio estructural de ~1000 líneas para ≤0,1 ms (2 % del tick); no se hace aquí.
3. *`Vec` nuevo de `holders_now` / partes del pool:* `held/egg-bodies` (huevos + lista de holders) ≈ 0 en todos los mundos medidos: sin base para tocarlo.
4. *Tasa de la vía rápida por pose de `build-bibites`:* no se cuenta; `build-bibites` cuesta ~135 ns por bibite (dos `sin_cos` y copiar la caja y el cuerpo del solver), el suelo de lo que hace; sin candidato.

Correcciones a §1: en Faithful a 1x la física da **un paso fino por tick** (`fine_steps` ≤ 1; el modo isla solo entra con soldaduras o agarres), no diez; los diez pasos son del modo lento (`RUSTIBITES_PHYS`).

**Tests añadidos:** `nested_physics_stages_are_timed_and_add_up_to_at_most_their_parent` (`world/tests.rs`), `the_solve_stage_is_split_into_setup_islands_and_merge` (`physics/tests.rs`) y `bridge_world_with_eggs_corpses_and_grabs_keeps_its_fingerprint_serial_and_pooled` (`world/tests.rs`, huella fijada `17432946795432055399`, comprobada también contra el código de `develop`).
