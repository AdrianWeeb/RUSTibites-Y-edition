# SPEC-048 — PhysicsBridgeAndIslandCost

- **Estado:** en curso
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
| 1 | Traspaso: temporizadores anidados en `build-bibites`, `build-eggs+held` y `bridge-after`; aplicar los candidatos de D4 que pasen D1 y D2 | — |
| 2 | Islas: temporizadores anidados en `solve`; confirmar o descartar la hipótesis del coste fijo por isla; aplicar los candidatos de D4 que pasen D1 y D2 | — |
| 3 | Cierre: tabla antes/después en esta spec, `PROFILING.md` (hotspots), índice y changelog | — |

## 5. Criterio de cierre

- [ ] Tests sintéticos de la sección 3 en verde
- [ ] `state_fingerprint` idéntico antes/después en serie y con pool (D1)
- [ ] Ganancia medida que cumple D2 en cada cambio que se queda (o etapa cerrada sin cambio, anotado)
- [ ] `scripts\check.ps1` exit 0
- [ ] Invariantes de `AGENTS.md` auditadas
- [ ] `docs/PROFILING.md` y `docs/CHANGELOG.md` actualizados
- [ ] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro

- 2026-12-17: borrador a partir de las mediciones de §1.
